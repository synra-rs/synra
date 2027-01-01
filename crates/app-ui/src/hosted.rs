//! A platform with an existing process owner may mount a single GPUI workspace.
use std::sync::Arc;

use gpui::{App, WindowOptions, prelude::*};
use synra_host::{Host, HostConfig, StartupPreferences};

use crate::{Source, Workspace, language, live::HostSlot};

/// Invoked when system back reaches the root of the navigation stack.
pub struct RootBack(pub fn());
impl gpui::Global for RootBack {}

/// Bind to the caller's host. No profile is opened by this entry point.
pub fn open_hosted(cx: &mut App, options: WindowOptions, config: HostConfig, owner: Arc<Host>) {
    let startup = StartupPreferences {
        system_language: owner.language(),
        ..Default::default()
    };
    crate::initialize(cx, language::Startup(startup));
    let slot = Arc::new(HostSlot::attached(owner));
    cx.set_global(crate::handoff::Links(slot.opens.clone()));
    let source = Source::Live(config, slot);
    let open = cx.open_window(options, move |w, cx| {
        cx.new(|cx| Workspace::new(source, w, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = open.await {
            panic!("workspace window: {error:#}");
        }
    })
    .detach();
    cx.activate(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_an_embedded_window_preserves_the_process_host() {
        let dir = tempfile::tempdir().unwrap();
        let config = HostConfig {
            directory: dir.path().into(),
            network: synra_host::Network::Loopback,
            display_name: None,
        };
        let host = Arc::new(Host::start(config).unwrap());
        let epoch = host.snapshot().epoch;
        for _ in 0..2 {
            let slot = HostSlot::attached(host.clone());
            assert!(std::ptr::eq(slot.get().unwrap(), host.as_ref()));
            slot.shutdown().unwrap();
            assert_eq!(host.snapshot().epoch, epoch);
            assert!(!host.subscribe().is_closed());
        }
        host.shutdown(std::time::Duration::from_secs(8)).unwrap();
    }
}
