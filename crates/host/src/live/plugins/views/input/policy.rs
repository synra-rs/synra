//! Bind one connection to its original authorized peer. No network I/O under a host lock.
use super::{Control, PluginKey};
use crate::live::{State, plugins::permits};
use anyhow::{Context, Result, ensure};
use std::{
    sync::{Arc, Weak},
    time::Duration,
};
use synra_capability::Capability;
use synra_core::{PeerLink, dial_peer, input::Policy, reading_millis};
use synra_protocol::{DeviceId, PluginId};
use synra_store::sqlite::now_ms;

impl State {
    pub(in crate::live) fn mobile_input(&self) -> bool {
        #[cfg(any(test, feature = "test-peer"))]
        if let Some(sim) = &self.simulation {
            return sim.mobile();
        }
        cfg!(target_os = "android")
    }
}

pub(super) fn candidate(state: &State, key: &PluginKey, peer: DeviceId) -> Result<String> {
    ensure!(
        state.mobile_input() && !state.stop.is_cancelled(),
        "本设备无法发起控制"
    );
    let db = state.db.lock();
    let auth = db
        .plugin_ui_snapshot(key.id.as_str())?
        .context("插件未安装")?;
    ensure!(
        auth.authority.permits_ui() && auth.authority.revision == key.revision,
        "插件授权已变化"
    );
    for cap in [
        "device:list",
        "device:input",
        &format!("device:send:{peer}"),
    ] {
        ensure!(
            permits(&auth.grants, &Capability::parse(cap)?),
            "缺少设备控制权限"
        );
    }
    let row = db
        .paired_device(&peer.to_string())?
        .filter(|p| !p.blocked)
        .context("设备未配对")?;
    drop(db);
    // The remote input handshake verifies the receiver and its grant.
    // A paired platform label is neither authorization nor proof of support.
    ensure!(
        state.kernel.lock().recent_address(peer, now_ms()).is_some(),
        "目标设备离线"
    );
    Ok(row.display_name)
}

pub(super) struct SenderPolicy(pub Weak<Control>);

impl SenderPolicy {
    fn live(&self, target: DeviceId) -> Result<(Arc<Control>, Arc<State>), String> {
        let control = self
            .0
            .upgrade()
            .filter(|c| c.target == target && c.current())
            .ok_or("input page closed")?;
        let state = control
            .state
            .upgrade()
            .filter(|s| !s.stop.is_cancelled() && s.mobile_input())
            .ok_or("host stopped")?;
        Ok((control, state))
    }
}

impl Policy for SenderPolicy {
    fn authorize(&self, peer: DeviceId, plugin: &PluginId, receiving: bool) -> Result<i64, String> {
        let (control, state) = self.live(peer)?;
        if receiving || *plugin != control.key.id {
            return Err("invalid input owner".into());
        }
        // The grant set checked at admission is immutable for this authority revision.
        let db = state.db.lock();
        let active = db
            .plugin_authority(plugin.as_str())
            .ok()
            .flatten()
            .is_some_and(|a| a.permits_ui() && a.revision == control.key.revision);
        let paired = db
            .paired_device(&peer.to_string())
            .ok()
            .flatten()
            .is_some_and(|p| !p.blocked);
        drop(db);
        if active && paired && control.current() {
            Ok(control.key.revision)
        } else {
            Err("input permission changed".into())
        }
    }

    fn peer_name(&self, peer: DeviceId) -> String {
        peer.to_string()
    }

    fn connect(&self, peer: DeviceId) -> Result<PeerLink, String> {
        let (_, state) = self.live(peer)?;
        let (config, mut flags, address) = {
            let kernel = state.kernel.lock();
            let address = kernel.recent_address(peer, now_ms()).ok_or("offline")?;
            let (config, flags) = kernel.dialling_parts();
            (config, flags, address)
        };
        #[cfg(any(test, feature = "test-peer"))]
        if state.simulation.is_some() && !address.ip().is_loopback() {
            return Err("expected loopback".into());
        }
        flags.timeout = Some(Duration::from_secs(2));
        // An isolated test can stall only the input socket, leaving discovery intact.
        let endpoint = address;
        #[cfg(test)]
        let endpoint = match state.simulation.as_ref().and_then(|s| *s.input_port.lock()) {
            Some(port) => std::net::SocketAddr::new(address.ip(), port),
            None => endpoint,
        };
        let link = dial_peer(&config, flags, endpoint, peer, reading_millis(now_ms()))
            .map_err(|_| "connection failed")?
            .into_link();
        if state.kernel.lock().recent_address(peer, now_ms()) != Some(address) {
            return Err("address changed".into());
        }
        Ok(link)
    }
}
