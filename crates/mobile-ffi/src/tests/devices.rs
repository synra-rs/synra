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
    assert!(
        restored
            .devices
            .iter()
            .any(|d| d.group == crate::DeviceGroup::Paired)
    );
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
        s.pairing.is_none()
            && s.devices
                .iter()
                .any(|d| d.group == crate::DeviceGroup::Blocked)
    });
    assert!(block(incoming.request).is_err());
    let row = || {
        b.snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == caller.local_id)
            .unwrap()
    };
    let mut wrong_action = row();
    wrong_action.group = crate::DeviceGroup::Paired;
    assert!(
        b.remove_relationship(blocked.epoch.clone(), wrong_action)
            .is_err()
    );
    let confirmed = row();
    assert!(confirmed.group == crate::DeviceGroup::Blocked);
    b.remove_relationship(blocked.epoch, confirmed).unwrap();
    until(&b.subscribe(), |s| {
        s.devices.iter().all(|d| {
            !matches!(
                d.group,
                crate::DeviceGroup::Blocked | crate::DeviceGroup::Paired
            )
        })
    });
}

#[test]
fn forget_rechecks_the_confirmed_row_and_pending_pairings() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = peers::hosts(&root);
    let epoch = a.snapshot().epoch;
    let other = b.snapshot().local_id;
    let row = || {
        a.snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == other)
            .unwrap()
    };
    let forget = |device| a.remove_relationship(epoch.clone(), device);
    let mut old = row();
    old.name.push_str(" (旧名称)");
    assert!(forget(old).is_err());
    assert_eq!(
        a.remove_relationship(b.snapshot().epoch, row()),
        Err(MobileError::Stale)
    );

    let c = MobileHost::start(root.path().join("third"), Network::Loopback).unwrap();
    c.host.discover_local(&a.host).unwrap();
    let local = a.snapshot().local_id;
    let seen = until(&c.subscribe(), |s| {
        s.devices.iter().any(|d| d.id == local && d.nearby)
    });
    c.device_action(seen.epoch, DeviceAction::Pair, local)
        .unwrap();
    let prompt = until(&a.subscribe(), |s| s.pairing.is_some())
        .pairing
        .unwrap();
    assert!(forget(row()).is_err());
    a.device_action(epoch.clone(), DeviceAction::Decline, prompt.request)
        .unwrap();
    until(&a.subscribe(), |s| s.pairing.is_none());
    let replay = row();
    assert!(replay.group == crate::DeviceGroup::Paired);
    forget(row()).unwrap();
    assert!(forget(replay).is_err());
    until(&a.subscribe(), |s| {
        !s.devices
            .iter()
            .any(|d| d.id == other && d.group == crate::DeviceGroup::Paired)
    });
    assert!(
        b.snapshot()
            .devices
            .iter()
            .any(|d| d.group == crate::DeviceGroup::Paired)
    );
}

#[test]
fn history_removal_is_local_and_rediscovery_requires_fresh_confirmation() {
    use crate::DeviceGroup::{History, Nearby};
    let root = tempfile::tempdir().unwrap();
    let start = |name| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let phone = start("phone");
    let peer = start("peer");
    let id = peer.snapshot().local_id;
    let discover = |host: &MobileHost| {
        host.host.discover_local(&peer.host).unwrap();
        until(&host.subscribe(), |s| {
            s.devices.iter().any(|d| d.id == id && d.group == Nearby)
        });
    };
    discover(&phone);
    phone.shutdown().unwrap();
    let phone = start("phone");
    let snapshot = phone.snapshot();
    let row = snapshot.devices.into_iter().find(|d| d.id == id).unwrap();
    assert!(row.group == History);
    discover(&phone);
    assert!(phone.remove_relationship(snapshot.epoch, row).is_err());
    phone.shutdown().unwrap();

    let phone = start("phone");
    let snapshot = phone.snapshot();
    let row = || {
        phone
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
    };
    let remove = |row| phone.remove_relationship(snapshot.epoch.clone(), row);
    let replay = row();
    let mut stale = row();
    stale.name.push_str(" changed");
    assert!(remove(stale).is_err());
    remove(row()).unwrap();
    until(&phone.subscribe(), |s| s.devices.iter().all(|d| d.id != id));
    assert!(remove(replay).is_err());
    phone.shutdown().unwrap();
    let phone = start("phone");
    assert!(phone.snapshot().devices.iter().all(|d| d.id != id));
    discover(&phone);
}

#[test]
fn clear_history_rejects_partial_or_stale_lists_and_keeps_nearby_peers() {
    use crate::DeviceGroup::{History, Nearby};
    let root = tempfile::tempdir().unwrap();
    let start = |name| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let phone = start("phone");
    let first = start("first");
    let second = start("second");
    let third = start("third");
    for peer in [&first, &second, &third] {
        phone.host.discover_local(&peer.host).unwrap();
    }
    until(&phone.subscribe(), |s| s.devices.len() == 3);
    phone.shutdown().unwrap();

    let phone = start("phone");
    let reviewed = phone.snapshot();
    assert_eq!(reviewed.devices.len(), 3);
    assert!(reviewed.devices.iter().all(|d| d.group == History));
    let clear = |rows| phone.clear_seen_history(reviewed.epoch.clone(), rows);
    let mut partial = phone.snapshot().devices;
    partial.pop();
    assert!(clear(partial).is_err());
    let mut renamed = phone.snapshot().devices;
    renamed[0].name.push('!');
    assert!(clear(renamed).is_err());
    assert!(
        phone
            .clear_seen_history(first.snapshot().epoch, phone.snapshot().devices)
            .is_err()
    );
    phone.host.discover_local(&first.host).unwrap();
    let latest = until(&phone.subscribe(), |s| {
        s.devices.iter().any(|d| d.group == Nearby)
    });
    assert!(clear(reviewed.devices).is_err());
    let rows = latest
        .devices
        .into_iter()
        .filter(|d| d.group == History)
        .collect();
    clear(rows).unwrap();
    let after = until(&phone.subscribe(), |s| s.devices.len() == 1);
    assert_eq!(after.devices[0].id, first.snapshot().local_id);
    assert_eq!(after.devices[0].group, Nearby);
    assert!(clear(vec![]).is_err());
    phone.shutdown().unwrap();
    let phone = start("phone");
    assert_eq!(phone.snapshot().devices.len(), 1);
    phone
        .clear_seen_history(phone.snapshot().epoch, phone.snapshot().devices)
        .unwrap();
    until(&phone.subscribe(), |s| s.devices.is_empty());
}
