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
    attached: Option<std::sync::Arc<Host>>,
    registry: Mutex<Option<gpui::Task<()>>>,
    #[cfg(all(test, feature = "smoke"))]
    update_passes: std::sync::atomic::AtomicUsize,
}

impl HostSlot {
    /// An embedded window may subscribe but must never claim or shut down the platform profile.
    pub(crate) fn attached(host: std::sync::Arc<Host>) -> Self {
        Self {
            attached: Some(host),
            ..Self::default()
        }
    }

    pub fn reserve(&self, profile: Profile) {
        *self.gate.lock() = Some(profile);
    }

    pub fn get(&self) -> Option<&Host> {
        self.attached.as_deref().or_else(|| self.host.get())
    }

    pub(super) fn start(
        &self,
        startup: synra_host::StartupPreferences,
    ) -> Result<(Subscription, Recovery)> {
        if let Some(host) = &self.attached {
            return Ok((host.subscribe(), Recovery::default()));
        }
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

    /// The profile owns one timer across all windows, including tray-only periods.
    pub(super) fn schedule_updates(
        self: &std::sync::Arc<Self>,
        executor: &gpui::BackgroundExecutor,
    ) {
        self.registry.lock().get_or_insert_with(|| {
            let owner = std::sync::Arc::downgrade(self);
            let clock = executor.clone();
            executor.spawn(async move {
                loop {
                    {
                        let Some(slot) = owner.upgrade() else { return };
                        let Some(host) = slot.get() else { return };
                        #[cfg(all(test, feature = "smoke"))]
                        slot.update_passes
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if host.poll_plugin_updates().is_err() {
                            eprintln!("synra: background update check unavailable");
                        }
                    }
                    clock.timer(Host::UPDATE_INTERVAL).await;
                }
            })
        });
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
        self.registry.lock().take();
        if let Some(host) = self.host.get() {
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

    #[gpui::test]
    fn one_background_schedule_survives_resubscription_and_stops_on_exit(
        cx: &mut gpui::TestAppContext,
    ) {
        use std::sync::{Arc, atomic::Ordering};
        let directory = tempfile::tempdir().unwrap();
        let slot = Arc::new(HostSlot::default());
        let config = HostConfig {
            directory: directory.path().into(),
            network: Network::Loopback,
            display_name: None,
        };
        crate::source::reserve(&config, &slot).unwrap();
        let passes = || slot.update_passes.load(Ordering::Relaxed);
        for _ in 0..2 {
            drop(slot.start(Default::default()).unwrap());
            slot.schedule_updates(&cx.background_executor);
            cx.run_until_parked();
            assert_eq!(passes(), 1);
        }
        cx.background_executor
            .advance_clock(Host::UPDATE_INTERVAL - Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(passes(), 1);
        cx.background_executor.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(passes(), 2);
        slot.shutdown().unwrap();
        cx.background_executor.advance_clock(Host::UPDATE_INTERVAL);
        cx.run_until_parked();
        assert_eq!(passes(), 2);
        assert!(Profile::claim(config).unwrap().is_some());
    }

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
