//! The foreground can't process a completion inside the selection change.
//! Use a real loopback host, with deterministic command outcomes and no pairing.
use super::*;
use crate::live::HostSlot;
use gpui::TestAppContext;
use std::sync::Arc;
use synra_host::{Catalog, HostConfig, Network};

#[gpui::test]
fn stale_device_errors_do_not_escape_to_the_workspace(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = HostConfig {
        directory: directory.path().to_owned(),
        display_name: None,
        network: Network::Loopback,
    };
    let slot = Arc::new(HostSlot::default());
    crate::source::reserve(&config, &slot).unwrap();
    drop(slot.start(Default::default()).unwrap());

    // Keep a stable two-device roster while the command goes through the
    // actual background worker and GPUI completion path.
    let window =
        cx.add_window(|window, cx| Workspace::new(Source::Local(Catalog::Sample(2)), window, cx));
    cx.run_until_parked();
    let (a, b) = window
        .update(cx, |view, _, cx| {
            view.source = Source::Live(config, slot.clone());
            let a = view.devices.current().unwrap().device_id;
            let b = view.devices.at(1).unwrap().device_id;
            view.device_command(a, |_| anyhow::bail!("A"), cx);
            view.devices.select(b);
            (a, b)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |view, _, cx| {
            assert!(!view.command_pending());
            assert!(view.error.is_none() && view.devices.action_error().is_none());
            view.device_command(a, |_| panic!("stale click"), cx);
            assert!(!view.command_pending());
            view.device_command(b, |_| anyhow::bail!("B"), cx);
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |view, _, cx| {
            assert!(view.error.is_none());
            assert_eq!(view.devices.action_error(), Some("B"));
            view.device_command(b, |_| Ok(()), cx);
            assert!(view.command_pending());
            assert!(view.devices.action_error().is_none());
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, window, _| {
            assert!(!view.command_pending());
            assert!(view.devices.is_selected(b));
            assert!(view.error.is_none() && view.devices.action_error().is_none());
            window.remove_window();
        })
        .unwrap();
    cx.run_until_parked();
    slot.shutdown().unwrap();
}
