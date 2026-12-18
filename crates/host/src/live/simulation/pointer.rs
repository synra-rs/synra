//! Test-only peer. Both endpoints must be local profiles, and the receiver
//! must already have a recorder. The sender represents an untrusted phone.
use super::{Host, State};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::sync::{Arc, Weak, mpsc};
use std::time::Duration;
use synra_core::{
    PeerLink, dial_peer,
    input::{Controller, Policy},
    reading_millis,
};
use synra_platform::pointer::{Command, Pointer};
use synra_protocol::{DeviceId, PluginId};
use synra_store::sqlite::now_ms;

#[derive(Debug, PartialEq)]
pub enum PointerEvent {
    Created,
    Applied(Command),
    Released,
}

struct Recording {
    events: mpsc::SyncSender<PointerEvent>,
    delay: Duration,
}

impl Pointer for Recording {
    fn apply(&mut self, command: Command) -> Result<(), String> {
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        self.events
            .try_send(PointerEvent::Applied(command))
            .map_err(|e| e.to_string())
    }
    fn release(&mut self) -> Result<(), String> {
        self.events
            .try_send(PointerEvent::Released)
            .map_err(|e| e.to_string())
    }
}

struct LocalPhone {
    state: Weak<State>,
    target: DeviceId,
}

impl Policy for LocalPhone {
    fn authorize(&self, peer: DeviceId, _: &PluginId, receiving: bool) -> Result<i64, String> {
        if !receiving
            && peer == self.target
            && self.state.upgrade().is_some_and(|s| !s.stop.is_cancelled())
        {
            Ok(1)
        } else {
            Err("test request no longer valid".into())
        }
    }
    fn peer_name(&self, _: DeviceId) -> String {
        "Test phone".into()
    }
    fn connect(&self, peer: DeviceId) -> Result<PeerLink, String> {
        let state = self.state.upgrade().ok_or("phone closed")?;
        let (config, flags, address) = {
            let kernel = state.kernel.lock();
            let address = kernel
                .recent_address(peer, now_ms())
                .filter(|addr| addr.ip().is_loopback() && peer == self.target)
                .ok_or("missing loopback device")?;
            let (config, flags) = kernel.dialling_parts();
            (config, flags, address)
        };
        dial_peer(&config, flags, address, peer, reading_millis(now_ms()))
            .map(|link| link.into_link())
            .map_err(|e| e.to_string())
    }
}

pub struct PointerProbe {
    controller: Controller,
    plugin: PluginId,
    handle: Value,
}

impl PointerProbe {
    #[cfg(test)]
    pub(crate) fn stop(&self) {
        self.controller.shutdown();
    }

    pub fn status(&self) -> Result<Value> {
        self.request(json!({"op":"status","session":self.handle}))
    }

    pub fn frame(&self, commands: &[Command]) -> Result<Value> {
        self.request(json!({"op":"frame","commands":commands,"session":self.handle}))
    }

    fn request(&self, body: Value) -> Result<Value> {
        let reply = self
            .controller
            .request(&self.plugin, &body.to_string())
            .map_err(anyhow::Error::msg)?;
        Ok(serde_json::from_str(&reply)?)
    }
}

impl Drop for PointerProbe {
    fn drop(&mut self) {
        self.controller.shutdown();
    }
}

impl Host {
    pub fn record_pointer(&self) -> Result<mpsc::Receiver<PointerEvent>> {
        self.record_pointer_with_delay(|| Duration::ZERO)
    }

    /// Sample a test delay once per approved connection, never on a real pointer.
    pub fn record_pointer_with_delay(
        &self,
        latency: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> Result<mpsc::Receiver<PointerEvent>> {
        let (tx, rx) = mpsc::sync_channel(256);
        self.loopback_state()?.register_pointer(Arc::new(move || {
            tx.try_send(PointerEvent::Created)
                .map_err(|e| e.to_string())?;
            Ok(Box::new(Recording {
                events: tx.clone(),
                delay: latency().min(Duration::from_millis(100)),
            }))
        }))?;
        Ok(rx)
    }

    pub fn probe_pointer(&self, receiver: &Host, id: &str) -> Result<PointerProbe> {
        let sender = self.loopback_state()?;
        ensure!(
            receiver.loopback_state()?.pointer_receiver().is_some(),
            "missing recorder"
        );
        let target = receiver.snapshot().local_id;
        let controller = Controller::new(Arc::new(LocalPhone {
            state: Arc::downgrade(&sender),
            target,
        }));
        let plugin = PluginId::parse(id)?;
        let request = json!({"op":"open","target":target});
        let response = controller
            .request(&plugin, &request.to_string())
            .map_err(anyhow::Error::msg)?;
        let mut state: Value = serde_json::from_str(&response)?;
        let handle = state.get_mut("session").context("missing handle")?.take();
        Ok(PointerProbe {
            controller,
            plugin,
            handle,
        })
    }
}
