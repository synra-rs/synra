//! Differential tests against actual typed SDK exports.
mod recorder;
mod reference;
use synra_plugin_api::gestures::Batch as GuestBatch;
use synra_plugin_api::view::{Component, ViewCall, ViewEffect, ViewInput};
const TARGET: &str = "00000000-0000-4000-8000-000000000234";
use super::*;
use recorder::Recorder;
use serde_json::Value;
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
        grants.insert_str("device:list").unwrap();
        instance.set_session(LinkerSession::new(
            PluginId::parse(PLUGIN).unwrap(),
            grants,
            Arc::new(Budget::new(Quota::default())),
            host.clone(),
        ));
        let mut guest = Self { instance, host };
        assert!(
            guest
                .call(Work::Activate {
                    config_json: "{}".into(),
                })
                .is_ok()
        );
        guest
    }

    fn call(&mut self, work: Work) -> CallOutcome {
        self.instance
            .call(&work, CallBudget::from_quota(&Quota::default()))
            .unwrap()
    }

    fn press(&mut self, node: u32, binding: &str, request: u64) {
        assert_eq!(
            self.call(Work::View(ViewCall::Interact {
                id: 1,
                node,
                binding: binding.into(),
                request,
                input: ViewInput::Press,
            })),
            CallOutcome::Effect(ViewEffect::Refresh)
        );
    }

    fn connect(&mut self) {
        let opened = self.call(Work::View(ViewCall::Open {
            id: 1,
            entry: "touchpad".into(),
            language: "zh-CN".into(),
            dark: true,
        }));
        assert!(matches!(opened, CallOutcome::View { .. }), "{opened:?}");
        self.press(10, "select", 1);
        assert!(self.host.closed());
        self.press(21, "connect", 2);
        assert!(!self.host.closed());
        let CallOutcome::View { nodes, root } = self.call(Work::View(ViewCall::Read(1))) else {
            panic!("missing touchpad")
        };
        let view = crate::view::Tree { nodes, root }
            .validate(&["stop"])
            .unwrap();
        assert!(
            matches!(view.component(4),Some(Component::GestureSurface {target,limit:2}) if target.to_string()==TARGET)
        );
    }

    fn finish(&mut self) -> Value {
        self.press(22, "stop", 3);
        assert!(self.host.closed());
        assert!(self.call(Work::View(ViewCall::Close(1))).is_ok());
        Value::Array(std::mem::take(&mut self.host.commands.lock()))
    }

    fn send(&mut self, batch: GuestBatch) -> Option<u64> {
        match self.call(Work::Gestures(batch)) {
            CallOutcome::HoldUntil(deadline) => deadline,
            other => panic!("gesture call failed: {other:?}"),
        }
    }

    fn baseline(&mut self, trace: &Value) -> Value {
        self.connect();
        for batch in reference::batches(trace) {
            self.send(batch);
        }
        self.finish()
    }

    fn dispatch(&mut self, cap: &mut Capture, reader: &mut Reader) -> usize {
        let mut count = 0;
        while let Some(batch) = reader.try_batch() {
            let guest = batch.into_guest(1, 7, 4).unwrap();
            count += guest.samples().len();
            let last = guest.samples().last().unwrap().id;
            let deadline = self.send(guest);
            cap.arm(last, deadline);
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
