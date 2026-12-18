//! Differential tests against the SDK-built Touchpad component. The JSON action
//! adapter is test-only. Keep the reference snapshots independent of Capture.
mod recorder;
use super::*;
use recorder::Recorder;
use serde_json::{Value, json};
use std::sync::Arc;
use synra_capability::CapabilitySet;
use synra_plugin_host::{
    engine::{
        Backend, BackendKind, CallBudget, CallOutcome, LinkerSession, PluginInstance, WasmBackend,
        WasmtimeBackend, Work,
    },
    quota::{Budget, Quota},
};
use synra_protocol::PluginId;

const PLUGIN: &str = "@synra-plugin/touchpad";
const AREA: Geometry = Geometry {
    width: 1080,
    height: 1920,
    scale: 2.5,
};

pub(crate) struct Guest {
    instance: Box<dyn PluginInstance>,
    host: Arc<Recorder>,
}

impl Guest {
    pub(crate) fn load() -> Self {
        let path = std::env::var_os("SYNRA_TOUCHPAD_WASM").expect("set SYNRA_TOUCHPAD_WASM");
        let backend = Arc::new(WasmtimeBackend::new(BackendKind::WasmtimeCranelift).unwrap());
        let artifact = backend
            .compile(&std::fs::read(path).unwrap(), PLUGIN)
            .unwrap();
        let mut instance = Backend::new(backend)
            .instantiate(artifact.as_ref())
            .unwrap();
        let host = Arc::new(Recorder::default());
        let mut grants = CapabilitySet::new();
        grants.insert_str("device:input").unwrap();
        grants.insert_str("action:declare:touchpad").unwrap();
        instance.set_session(LinkerSession::new(
            PluginId::parse(PLUGIN).unwrap(),
            grants,
            Arc::new(Budget::new(Quota::default())),
            host.clone(),
        ));
        let mut guest = Self { instance, host };
        guest.call(Work::Activate {
            config_json: "{}".into(),
        });
        guest
    }

    fn call(&mut self, work: Work) -> String {
        let result = self
            .instance
            .call(&work, CallBudget::from_quota(&Quota::default()))
            .unwrap();
        match result {
            CallOutcome::Ok(body) => body,
            other => panic!("guest call failed: {other:?}"),
        }
    }

    fn invoke(&mut self, args: Value) -> Value {
        let body = self.call(Work::InvokeAction {
            name: "touchpad".into(),
            args_json: args.to_string(),
        });
        serde_json::from_str(&body).unwrap()
    }

    fn connect(&mut self) {
        let status = self.invoke(json!({"op":"connect","target":"test-computer"}));
        assert_eq!(status["phase"], "active");
    }

    fn finish(&mut self) -> Value {
        let status = self.invoke(json!({"op":"disconnect"}));
        assert_eq!(status["phase"], "idle");
        assert!(self.host.closed());
        Value::Array(std::mem::take(&mut self.host.commands.lock()))
    }

    fn baseline(&mut self, trace: &Value) -> Value {
        self.connect();
        for frame in trace["reference"].as_array().unwrap() {
            let contacts = frame[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| json!({"id":p[0],"x":p[1],"y":p[2]}))
                .collect::<Vec<_>>();
            self.invoke(json!({"op":"frames","frames":[{"nowMs":frame[0],"contacts":contacts}]}));
        }
        self.finish()
    }

    fn dispatch(&mut self, cap: &mut Capture, reader: &mut Reader) -> usize {
        let mut count = 0;
        while let Some(batch) = reader.try_batch() {
            let rows = batch.current().unwrap();
            count += rows.len();
            let frames = rows
                .iter()
                .map(|sample| {
                    let contacts = sample
                        .contacts
                        .iter()
                        .map(|p| json!({"id":p.id,"x":p.x,"y":p.y}))
                        .collect::<Vec<_>>();
                    json!({"nowMs":sample.time_us/1000,"sampleId":sample.id,"contacts":contacts})
                })
                .collect::<Vec<_>>();
            let status = self.invoke(json!({"op":"frames","frames":frames}));
            assert_eq!(status["phase"], "active");
            let last = batch.current().unwrap().last().unwrap();
            cap.arm(last.id, status["holdUntilMs"].as_u64().map(|ms| ms * 1000));
        }
        count
    }

    pub(crate) fn hold_drag(&mut self, probe: Arc<crate::PointerProbe>) -> (Capture, Reader) {
        assert!(self.host.probe.set(probe.clone()).is_ok());
        self.connect();
        let (mut cap, mut reader) = Capture::new(AREA, 2, move |_| probe.stop()).unwrap();
        let point = [Contact {
            id: 1,
            x: 25.,
            y: 25.,
        }];
        for (at, change) in [
            (0, Change::Down(1)),
            (21000, Change::Up(1)),
            (62000, Change::Down(1)),
        ] {
            cap.input(at, AREA, change, &point).unwrap();
            self.dispatch(&mut cap, &mut reader);
        }
        let deadline = cap.deadline().unwrap();
        cap.tick(deadline).unwrap();
        self.dispatch(&mut cap, &mut reader);
        (cap, reader)
    }

    fn native(&mut self, trace: &Value) -> Value {
        self.connect();
        let (mut cap, mut reader) = Capture::new(AREA, 2, |_| {}).unwrap();
        let mut count = 0;
        for event in trace["events"].as_array().unwrap() {
            submit(&mut cap, event);
            count += self.dispatch(&mut cap, &mut reader);
        }
        assert_eq!(
            count,
            trace["reference"].as_array().unwrap().len(),
            "{}",
            trace["name"]
        );
        assert!(!cap.needs_frame());
        assert_eq!(cap.deadline(), None);
        self.finish()
    }
}

fn submit(cap: &mut Capture, event: &Value) {
    let at = event[0].as_u64().unwrap() * 1000;
    if event[1] == "tick" {
        cap.tick(at).unwrap();
        return;
    }
    let id = event[2].as_u64().unwrap() as u32;
    let change = match event[1].as_str() {
        Some("down") => Change::Down(id),
        Some("up") => Change::Up(id),
        Some("move") => Change::Move,
        _ => panic!("invalid test change"),
    };
    let points = event[3]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| Contact {
            id: p[0].as_u64().unwrap() as u32,
            x: p[1].as_f64().unwrap() * AREA.scale,
            y: p[2].as_f64().unwrap() * AREA.scale,
        })
        .collect::<Vec<_>>();
    cap.input(at, AREA, change, &points).unwrap();
}

#[test]
#[ignore = "requires SYNRA_TOUCHPAD_WASM from the Touchpad component build"]
fn touchpad_matches_reference_frames_and_ordered_commands() {
    let traces: Vec<Value> =
        serde_json::from_str(include_str!("../../../../fixtures/gestures/traces.json")).unwrap();
    assert!(traces.len() >= 6);
    let mut guest = Guest::load();
    for trace in traces {
        let expected = guest.baseline(&trace);
        assert_eq!(expected, trace["commands"], "baseline {}", trace["name"]);
        assert_eq!(guest.native(&trace), expected, "native {}", trace["name"]);
    }
}
