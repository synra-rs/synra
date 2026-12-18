use std::{sync::OnceLock, time::Duration};

use anyhow::{Context as _, Result};
use parking_lot::Mutex;
use synra_host::{Host, Profile, Recovery, Subscription};

/// Only worker threads take the gate. Shutdown also waits for a pending start
/// if the user closes the window before the first snapshot reaches GPUI.
#[derive(Default)]
pub(crate) struct HostSlot {
    #[cfg(windows)]
    pub(crate) opens: std::sync::Arc<crate::opening::Inbox>,
    gate: Mutex<Option<Profile>>,
    host: OnceLock<Host>,
}

impl HostSlot {
    pub fn reserve(&self, profile: Profile) {
        *self.gate.lock() = Some(profile);
    }

    pub fn get(&self) -> Option<&Host> {
        self.host.get()
    }

    pub(super) fn start(
        &self,
        startup: synra_host::StartupPreferences,
    ) -> Result<(Subscription, Recovery)> {
        let mut gate = self.gate.lock();
        let profile = gate.as_mut().context("宿主正在退出")?;
        let recovery = profile.begin_desktop();
        // A destroyed window drops its subscription. Reopening only needs
        // a fresh snapshot stream from the same running host.
        if let Some(host) = self.host.get() {
            return Ok((host.subscribe(), recovery));
        }
        let host = profile.start_with_preferences(startup)?;
        let subscription = host.subscribe();
        self.host
            .set(host)
            .map_err(|_| anyhow::anyhow!("宿主已启动"))?;
        Ok((subscription, recovery))
    }

    pub(crate) fn acknowledge_exit(&self) -> Result<Recovery> {
        self.gate
            .lock()
            .as_mut()
            .context("宿主正在退出")?
            .acknowledge_exit()
    }

    pub fn shutdown(&self) -> Result<()> {
        let mut gate = self.gate.lock();
        if let Some(host) = self.get() {
            host.shutdown(Duration::from_secs(8))?;
        }
        if let Some(profile) = gate.as_mut() {
            profile.finish_desktop()?;
        }
        *gate = None;
        Ok(())
    }
}

#[cfg(all(test, feature = "smoke"))]
mod tests {
    use super::*;
    use synra_host::{HostConfig, Network};

    #[test]
    fn quit_before_background_start_cancels_the_pending_worker() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let config = HostConfig {
            directory: directory.path().into(),
            network: Network::Loopback,
            display_name: None,
        };
        let slot = HostSlot::default();
        slot.reserve(Profile::claim(config.clone())?.unwrap());
        slot.shutdown()?;
        assert!(slot.start(Default::default()).is_err());
        slot.shutdown()?;
        assert!(Profile::claim(config)?.is_some());
        Ok(())
    }
}
