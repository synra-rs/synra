//! Drive the real transfer protocol from a test peer, with no production file picker.
use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use synra_core::{PeerLink, dial_peer, reading_millis, send_file};
use synra_protocol::{DeviceId, TraceId};
use synra_store::sqlite::now_ms;

use super::Host;

impl Host {
    pub(super) fn fixture_link(&self, peer: DeviceId) -> Result<PeerLink> {
        let (config, flags, address) = {
            let live = self.running.lock();
            let state = &live.as_ref().context("sender not running")?.state;
            let kernel = state.kernel.lock();
            let address = kernel
                .recent_address(peer, now_ms())
                .context("missing peer")?;
            let (config, flags) = kernel.dialling_parts();
            (config, flags, address)
        };
        ensure!(address.ip().is_loopback(), "test peer must use loopback");
        Ok(dial_peer(&config, flags, address, peer, reading_millis(now_ms()))?.into_link())
    }

    pub fn send_loopback_fixture(&self, peer: DeviceId, path: &Path) -> Result<()> {
        let mut link = self.fixture_link(peer)?;
        send_file(
            &mut link,
            path,
            4096,
            TraceId::new(),
            now_ms(),
            Instant::now() + Duration::from_secs(12),
        )?;
        Ok(())
    }
}
