//! The linker calls this synchronously on the Wasm worker thread. Background events,
//! actions, ticks and pure reads have no input authority even with a matching grant.
use super::{Control, PluginKey, Signal, State, policy};
use crate::{DeviceId, SessionId};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    sync::{Arc, OnceLock, atomic::AtomicBool},
};
use synra_core::input::Controller;
use synra_plugin_host::CallError;
use synra_protocol::PluginId;

struct Press {
    signal: Arc<Signal>,
    key: PluginKey,
    visibility: u64,
    view: u64,
    revision: u64,
}

enum Scope {
    Button(Press),
    Samples(Arc<Control>),
}

thread_local! {
    static CURRENT: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        CURRENT.take();
    }
}

fn scoped<T>(scope: Scope, call: impl FnOnce() -> T) -> T {
    CURRENT.set(Some(scope));
    let _reset = Reset;
    call()
}

pub(in crate::live::plugins::views) fn press<T>(
    signal: &Arc<Signal>,
    key: &PluginKey,
    visibility: u64,
    view: u64,
    revision: u64,
    call: impl FnOnce() -> T,
) -> T {
    signal.clipboard.begin();
    scoped(
        Scope::Button(Press {
            signal: signal.clone(),
            key: key.clone(),
            visibility,
            view,
            revision,
        }),
        call,
    )
}

pub(super) fn sample<T>(control: &Arc<Control>, call: impl FnOnce() -> T) -> T {
    scoped(Scope::Samples(control.clone()), call)
}

pub(in crate::live::plugins::views) fn with_press<T>(
    id: &PluginId,
    f: impl FnOnce(&Signal, u64) -> T,
) -> Option<T> {
    CURRENT.with_borrow(|scope| {
        let Some(Scope::Button(press)) = scope else {
            return None;
        };
        (&press.key.id == id && press.signal.current(press.visibility))
            .then(|| f(&press.signal, press.visibility))
    })
}

impl Press {
    fn offer(&self, state: &Arc<State>, target: DeviceId) -> Result<String> {
        let name = policy::candidate(state, &self.key, target)?;
        let proposal = SessionId::new();
        let mut slot = self.signal.input.lock();
        ensure!(
            slot.is_none() && self.signal.current(self.visibility),
            "input unavailable"
        );
        *slot = Some(Arc::new_cyclic(|weak| Control {
            state: Arc::downgrade(state),
            lease: Arc::downgrade(&self.signal),
            key: self.key.clone(),
            visibility: self.visibility,
            view: self.view,
            generation: self.revision,
            target,
            name,
            proposal,
            controller: Controller::new(Arc::new(policy::SenderPolicy(weak.clone()))),
            binding: OnceLock::new(),
            session: OnceLock::new(),
            capture: OnceLock::new(),
            timing: OnceLock::new(),
            stopped: AtomicBool::new(false),
        }));
        drop(slot);
        Ok(json!({"session":proposal,"target":target,"phase":"pending"}).to_string())
    }
}

fn invoke(scope: Option<&Scope>, state: &Arc<State>, id: &PluginId, raw: &str) -> Result<String> {
    ensure!(raw.len() <= 16_384, "input too large");
    let mut body: Value = serde_json::from_str(raw)?;
    match (scope, body["op"].as_str()) {
        (Some(Scope::Button(press)), Some("open")) if &press.key.id == id => {
            press.offer(state, serde_json::from_value(body["target"].clone())?)
        }
        (Some(Scope::Samples(c)), Some("frame")) if &c.key.id == id && c.current() => {
            let ticket: SessionId = serde_json::from_value(body["session"].clone())?;
            ensure!(
                ticket == c.proposal && c.session.get().is_some(),
                "invalid session"
            );
            body["session"] = json!(c.session.get());
            let mut reply = c.send(&body)?;
            reply["session"] = json!(c.proposal);
            Ok(reply.to_string())
        }
        (Some(Scope::Samples(c)), Some("close")) if &c.key.id == id => {
            ensure!(body["session"] == json!(c.proposal), "invalid session");
            c.stop();
            Ok(json!({"phase":"ended"}).to_string())
        }
        // A new interaction has already stopped the previous session synchronously.
        (Some(Scope::Button(p)), Some("close"))
            if &p.key.id == id && p.signal.current(p.visibility) =>
        {
            Ok(json!({"phase":"ended"}).to_string())
        }
        _ => bail!("invalid input operation"),
    }
}

pub(in crate::live::plugins) fn request(
    state: &Arc<State>,
    id: &PluginId,
    raw: &str,
) -> Result<String, CallError> {
    CURRENT
        .with_borrow(|scope| invoke(scope.as_ref(), state, id, raw))
        .map_err(|_| CallError::new(CallError::CAPABILITY_DENIED, "请在已授权的前台触摸区域操作"))
}
