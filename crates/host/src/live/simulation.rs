//! Only constructed for isolated loopback profiles in smoke and test builds.
//! Recording never calls a native input API.
mod pointer;
pub use pointer::{PointerEvent, PointerProbe};

use super::{Arc, AtomicBool, Host, Mutex, State};
use anyhow::{Context, Result};
use std::sync::atomic::Ordering;
use synra_plugin_host::CallError;

#[cfg(test)]
pub(super) type HeldEvent = (synra_core::plugin_events::DeviceEvent, String);

#[derive(Default)]
pub(super) struct Simulation {
    controller: AtomicBool,
    pub(super) mobile_peer: Mutex<Option<String>>,
    keys: Mutex<Option<Vec<String>>>,
    #[cfg(test)]
    pub messages: Mutex<Option<Vec<Option<HeldEvent>>>>,
    #[cfg(test)]
    pub duplicate_next: AtomicBool,
    #[cfg(test)]
    pub reject_device_notice: AtomicBool,
    #[cfg(test)]
    pub after_device_read: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(test)]
    pub input_port: Mutex<Option<u16>>,
}

impl Simulation {
    pub(super) fn mobile(&self) -> bool {
        self.controller.load(Ordering::Acquire)
    }

    pub(super) fn records_keys(&self) -> bool {
        self.keys.lock().is_some()
    }

    pub(super) fn record(&self, chord: &str) -> Result<Option<String>, CallError> {
        let mut keys = self.keys.lock();
        let log = keys
            .as_mut()
            .filter(|v| v.len() < 256 && chord.len() <= 64)
            .ok_or_else(|| CallError::new("unsupported", "key recorder unavailable"))?;
        log.push(chord.into());
        Ok(None)
    }
}

impl Host {
    fn loopback_state(&self) -> Result<Arc<State>> {
        let state = self
            .running
            .lock()
            .as_ref()
            .context("host stopped")?
            .state
            .clone();
        anyhow::ensure!(state.simulation.is_some(), "requires a loopback profile");
        Ok(state)
    }

    /// Use the same reviewed name and relationship as an interactive removal.
    pub fn forget_test_peer(&self, peer: crate::DeviceId) -> Result<()> {
        self.loopback_state()?;
        let snapshot = self.snapshot();
        let card = snapshot
            .devices
            .iter()
            .find(|card| card.device_id == peer)
            .context("test peer missing from device list")?;
        self.remove_relationship(peer, &card.display_name, crate::DeviceChange::Forget)
    }

    /// Ask a forwarded emulator discovery socket. Never send a LAN broadcast.
    pub fn query_test_port(&self, port: u16) -> Result<()> {
        self.loopback_state()?
            .discovery
            .lock()
            .query_loopback(port)?;
        Ok(())
    }

    /// Return only a loopback TCP endpoint for the matching local device bridge.
    pub fn test_port(&self, peer: crate::DeviceId) -> Result<u16> {
        let state = self.loopback_state()?;
        let addr = state
            .kernel
            .lock()
            .recent_address(peer, synra_store::sqlite::now_ms())
            .context("test peer offline")?;
        anyhow::ensure!(
            addr.ip().is_loopback(),
            "expected local emulator forwarding"
        );
        Ok(addr.port())
    }

    /// Present this isolated host as a mobile controller to its guests.
    pub fn emulate_controller(&self, enabled: bool) -> Result<()> {
        let state = self.loopback_state()?;
        state
            .simulation
            .as_ref()
            .unwrap()
            .controller
            .store(enabled, Ordering::Release);
        Ok(())
    }

    /// Model the other end of a mobile pairing in a desktop loopback test.
    pub fn emulate_mobile_peer(&self, peer: crate::DeviceId) -> Result<()> {
        let state = self.loopback_state()?;
        *state.simulation.as_ref().unwrap().mobile_peer.lock() = Some(peer.to_string());
        Ok(())
    }

    /// Enable the recording adapter. Execution still requires an explicit grant.
    pub fn record_simulated_keys(&self) -> Result<()> {
        let state = self.loopback_state()?;
        state
            .simulation
            .as_ref()
            .unwrap()
            .keys
            .lock()
            .get_or_insert_with(Vec::new);
        Ok(())
    }

    pub fn simulated_keys(&self) -> Result<Vec<String>> {
        let state = self.loopback_state()?;
        Ok(state
            .simulation
            .as_ref()
            .unwrap()
            .keys
            .lock()
            .clone()
            .unwrap_or_default())
    }
}
