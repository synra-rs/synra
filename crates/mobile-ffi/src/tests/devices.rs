use super::*;

#[test]
fn rename_reaches_the_peer_without_restarting_or_losing_identity() {
    let root = tempfile::tempdir().unwrap();
    let start = |name| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let phone = start("phone");
    let peer = start("peer");
    let initial = phone.snapshot();
    let rename = |value: &str| {
        phone.rename_device(
            initial.epoch.clone(),
            initial.local_name.clone(),
            value.into(),
        )
    };
    assert_eq!(initial.name_max_bytes, 64);
    for bad in [" ", "bad\nname", "bad\u{2028}name", &"名".repeat(22)] {
        assert!(rename(bad).is_err());
    }
    peer.host.discover_local(&phone.host).unwrap();
    let feed = peer.subscribe();
    until(&feed, |s| {
        s.devices.iter().any(|d| d.name == initial.local_name)
    });
    let name = "名".repeat(20) + "🦀";
    assert_eq!(rename(&format!("  {name} ")).unwrap(), name);
    let saved = until(&phone.subscribe(), |s| s.local_name == name);
    assert_eq!(saved.local_id, initial.local_id);
    assert_eq!(rename("stale"), Err(MobileError::Stale));
    peer.host.discover_local(&phone.host).unwrap();
    until(&feed, |s| {
        s.devices
            .iter()
            .any(|d| d.id == saved.local_id && d.name == name)
    });
    peers::pair(&phone, &peer);
    phone.shutdown().unwrap();
    let reopened = start("phone");
    let restored = reopened.snapshot();
    assert_eq!(restored.local_id, initial.local_id);
    assert_eq!(restored.local_name, name);
    assert!(restored.devices.iter().any(|d| d.paired));
    assert_eq!(
        reopened.rename_device(initial.epoch, name, "old UI".into()),
        Err(MobileError::Stale)
    );
}

#[test]
fn scan_cancellation_checks_the_request_and_session() {
    let root = tempfile::tempdir().unwrap();
    let host = MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let feed = host.subscribe();
    let epoch = host.snapshot().epoch;
    assert_eq!(host.start_scan(String::new()), Err(MobileError::Stale));
    let start = || host.start_scan(epoch.clone()).unwrap();
    let cancel = |id| host.cancel_scan(epoch.clone(), id);
    start();
    let first = until(&feed, |s| s.scan_request.is_some())
        .scan_request
        .unwrap();
    start();
    let second = until(&feed, |s| {
        s.scan_request.as_ref().is_some_and(|id| id != &first)
    })
    .scan_request
    .unwrap();
    assert_eq!(cancel("invalid".into()), Err(MobileError::InvalidId));
    assert_eq!(cancel(first), Err(MobileError::Stale));
    assert_eq!(
        host.cancel_scan(String::new(), second.clone()),
        Err(MobileError::Stale)
    );
    cancel(second.clone()).unwrap();
    until(&feed, |s| s.scan_request.is_none());
    assert_eq!(cancel(second), Err(MobileError::Stale));
    start();
    until(&feed, |s| s.scan_request.is_some());
    until(&feed, |s| s.scan_request.is_none());
}

#[test]
fn block_targets_the_incoming_prompt_and_unblock_does_not_pair() {
    let root = tempfile::tempdir().unwrap();
    let start = |name| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let a = start("caller");
    let b = start("receiver");
    a.host.discover_local(&b.host).unwrap();
    let caller = until(&a.subscribe(), |s| s.devices.iter().any(|d| d.nearby));
    a.device_action(caller.epoch, DeviceAction::Pair, b.snapshot().local_id)
        .unwrap();
    let offer = until(&b.subscribe(), |s| s.pairing.is_some());
    let incoming = offer.pairing.unwrap();
    assert!(incoming.incoming);
    let block = |id| b.device_action(offer.epoch.clone(), DeviceAction::Block, id);
    assert!(block(caller.local_id.clone()).is_err());
    block(incoming.request.clone()).unwrap();
    let blocked = until(&b.subscribe(), |s| {
        s.pairing.is_none() && s.devices.iter().any(|d| d.blocked)
    });
    assert!(block(incoming.request).is_err());
    b.device_action(blocked.epoch, DeviceAction::Unblock, caller.local_id)
        .unwrap();
    until(&b.subscribe(), |s| {
        s.devices.iter().all(|d| !d.blocked && !d.paired)
    });
}
