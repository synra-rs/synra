//! A temporary worker owns each status socket. Never dial while holding the Wasm runtime.
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use synra_core::{PeerLink, dial_peer, plugin_events::PluginProbe, reading_millis};
use synra_plugin_host::CallError;
use synra_protocol::{DeviceId, ErrorCode, PluginId, RequestId};
use synra_store::sqlite::now_ms;

use super::State;

// Apply across profiles. No idle threads for installations without plugins.
const LIMIT: usize = 4;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

struct Slot;

impl Slot {
    fn claim() -> Result<Self, CallError> {
        ACTIVE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < LIMIT).then_some(n + 1)
            })
            .map(|_| Self)
            .map_err(|_| busy())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

fn busy() -> CallError {
    CallError::new(ErrorCode::RateLimited.as_str(), "对端检查繁忙，请稍后重试")
}

impl State {
    pub(super) fn probe_status(
        self: &Arc<Self>,
        plugin: &PluginId,
        target: DeviceId,
        capability: Option<&str>,
    ) -> Result<RequestId, CallError> {
        let probe = self
            .events
            .prepare_probe(plugin, target, capability, now_ms())
            .map_err(|error| CallError::new(error.code.as_str(), error.message))?;
        if self
            .kernel
            .lock()
            .recent_address(target, now_ms())
            .is_none()
        {
            return Err(CallError::new(
                ErrorCode::DeviceOffline.as_str(),
                "目标已离线",
            ));
        }
        let slot = Slot::claim()?;
        let ticket = probe.request_id();
        let state = Arc::clone(self);
        let mut workers = self.outbound_workers.lock();
        if self.stop.is_cancelled() {
            return Err(CallError::new("stopped", "宿主已停止"));
        }
        workers.spawn_limited("plugin-status", LIMIT, move || {
            let _slot = slot;
            let link = connect(&state, &probe);
            if let Err(error) = probe.finish(link) {
                tracing::debug!(request = %ticket, code = error.code.as_str(), "discarded plugin status");
            }
        }).map_err(|_| busy())?;
        super::views::record_probe(ticket);
        Ok(ticket)
    }
}

fn connect(state: &State, probe: &PluginProbe) -> Result<PeerLink, ErrorCode> {
    let left = probe.time_left().map_err(|error| error.code)?;
    let target = probe.target();
    let (config, mut flags, address) = {
        let kernel = state.kernel.lock();
        let address = kernel
            .recent_address(target, now_ms())
            .ok_or(ErrorCode::DeviceOffline)?;
        let (config, flags) = kernel.dialling_parts();
        (config, flags, address)
    };
    let timeout = left.min(Duration::from_secs(2));
    flags.timeout = Some(timeout);
    let started = Instant::now();
    let link = dial_peer(&config, flags, address, target, reading_millis(now_ms()))
        .map_err(|_| {
            if started.elapsed() >= timeout {
                ErrorCode::Timeout
            } else {
                ErrorCode::TransportNotOpen
            }
        })?
        .into_link();
    if state.kernel.lock().recent_address(target, now_ms()) != Some(address) {
        return Err(ErrorCode::DeviceOffline);
    }
    Ok(link)
}
