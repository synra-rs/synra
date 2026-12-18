//! A GPUI test window attached to an isolated, manually refreshed loopback host.
use super::*;
use crate::workspace::Page;
use gpui::TestAppContext;
use std::time::{Duration, Instant};
use synra_host::{Catalog, HostConfig, Network};

pub(crate) struct Session {
    pub window: gpui::WindowHandle<Workspace>,
    pub slot: Arc<HostSlot>,
    pub temp: tempfile::TempDir,
}

pub(crate) fn wait_for(
    host: &synra_host::Host,
    ready: impl Fn(&Snapshot) -> bool,
) -> Arc<Snapshot> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snapshot = host.snapshot();
        if ready(&snapshot) {
            return snapshot;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for host snapshot"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Session {
    pub fn open(cx: &mut TestAppContext, page: Page) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let config = HostConfig {
            directory: temp.path().into(),
            network: Network::Loopback,
            display_name: None,
        };
        let slot = Arc::new(HostSlot::default());
        crate::source::reserve(&config, &slot).unwrap();
        drop(slot.start(Default::default()).unwrap());
        let host = slot.get().unwrap();
        wait_for(host, |s| s.plugins.ready);
        let window =
            cx.add_window(|w, cx| Workspace::new(Source::Local(Catalog::Sample(2)), w, cx));
        cx.run_until_parked();
        window
            .update(cx, |view, w, cx| {
                view.source = Source::Live(config, slot.clone());
                view.live.snapshot = Some(host.snapshot());
                view.navigate(page, w, cx);
            })
            .unwrap();
        Self { window, slot, temp }
    }

    pub fn close(self, cx: &mut TestAppContext) {
        self.window.update(cx, |_, w, _| w.remove_window()).unwrap();
        cx.run_until_parked();
        self.slot.shutdown().unwrap();
    }
}
