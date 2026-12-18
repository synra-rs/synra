//! Two isolated hosts and a GPUI window. No OS registration or clipboard writes.
use super::*;
use crate::live::test_session::{Session, wait_for};
use crate::opening::device_link;
use gpui::TestAppContext;
use std::sync::Arc;
use synra_host::{Host, HostConfig, Network, PairingAction};

fn offer(session: &Session, device: DeviceId) -> RequestId {
    let open = Open::argument(device_link(device).as_ref()).unwrap();
    let request = open.id;
    session.slot.opens.admit(open).unwrap();
    request
}

#[gpui::test]
fn device_link_waits_for_the_host_and_preserves_a_newer_request(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Home);
    let host = session.slot.get().unwrap();
    let device = DeviceId::new();
    let first = offer(&session, device);
    let local = host.snapshot().local_id;
    let next = offer(&session, local);
    session
        .window
        .update(cx, |v, w, cx| {
            let initial = v.live.snapshot.take().unwrap();
            v.refresh_open(cx);
            assert_eq!(v.link_action(device), Action::Wait);
            v.handle_device_link(first, Action::Scan, w, cx);
            assert!(!v.command_pending());
            let mut unreadable = initial.clone();
            Arc::make_mut(&mut unreadable).notice = Some(Event::DeviceRead);
            v.live.snapshot = Some(unreadable);
            assert_eq!(v.link_action(device), Action::Retry);
            v.live.snapshot = Some(initial);
            assert_eq!(v.link_action(device), Action::Scan);
            assert!(!v.command_pending());
            v.resolve_open(first, false, w, cx);
            v.handle_device_link(first, Action::Scan, w, cx);
            assert_eq!(v.link_action(local), Action::Local);
            assert!(!v.command_pending() && v.page == Page::Home);
            assert_eq!(session.slot.opens.peek().unwrap().id, next);
        })
        .unwrap();
    assert!(host.snapshot().scan.is_none());
    session.close(cx);
}

#[gpui::test]
fn device_link_scans_only_on_request_then_opens_the_exact_unpaired_peer(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Home);
    let host = session.slot.get().unwrap();
    let peer = Host::start(HostConfig {
        directory: session.temp.path().join("peer"),
        display_name: Some("Nearby".into()),
        network: Network::Loopback,
    })
    .unwrap();
    let device = peer.snapshot().local_id;
    let id = offer(&session, device);
    session
        .window
        .update(cx, |v, w, cx| {
            v.refresh_open(cx);
            v.handle_device_link(id, Action::Scan, w, cx);
            assert!(v.command_pending());
        })
        .unwrap();
    cx.run_until_parked();
    let scanning = wait_for(host, |s| s.scan.is_some());
    session
        .window
        .update(cx, |v, w, cx| {
            v.live.snapshot = Some(scanning);
            assert_eq!(v.link_action(device), Action::Scanning);
            v.handle_device_link(id, Action::Scan, w, cx);
            assert!(!v.command_pending());
        })
        .unwrap();

    host.discover_local(&peer).unwrap();
    let found = wait_for(host, |s| s.devices.iter().any(|d| d.device_id == device));
    session
        .window
        .update(cx, |v, w, cx| {
            v.replace_devices(found.devices.clone(), found.nearby.clone());
            v.live.snapshot = Some(found);
            v.devices.search("filtered out");
            assert_eq!(v.link_action(device), Action::View);
            v.handle_device_link(id, Action::Scan, w, cx);
            assert!(v.page == Page::Home && !v.command_pending());
            v.handle_device_link(id, Action::View, w, cx);
            assert!(v.page == Page::Devices && v.devices.is_selected(device));
            assert!(v.list_focus.is_focused(w));
            assert!(session.slot.opens.peek().is_none());
            assert!(v.live.confirm.is_none() && !v.command_pending());
            v.navigate(Page::Home, w, cx);
            v.handle_device_link(id, Action::View, w, cx);
            assert!(v.page == Page::Home);
        })
        .unwrap();
    assert!(host.snapshot().pairing.is_none() && peer.snapshot().pairing.is_none());

    // The foreground still displays the previous snapshot. A new prompt wins.
    let next = offer(&session, device);
    host.pairing(PairingAction::Start(device)).unwrap();
    let pending = wait_for(host, |s| s.pairing.is_some());
    session
        .window
        .update(cx, |v, w, cx| {
            v.handle_device_link(next, Action::View, w, cx);
            assert!(v.page == Page::Home);
            assert_eq!(session.slot.opens.peek().unwrap().id, next);
            v.live.snapshot = Some(pending);
            assert_eq!(v.link_action(device), Action::Wait);
        })
        .unwrap();
    session.close(cx);
}
