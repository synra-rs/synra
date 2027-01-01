use super::*;
use std::time::Instant;
use synra_host::{DeviceChange, HostConfig, Network, directory::SeenHistory};
use synra_store::{DB_FILE_NAME, Seen, SynraDb, sqlite::Paired};

pub(super) fn config(root: &tempfile::TempDir, name: &str) -> HostConfig {
    HostConfig {
        directory: root.path().join(name),
        display_name: Some(name.to_string()),
        network: Network::Loopback,
    }
}

pub(super) fn wait(host: &Host, predicate: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let snap = host.snapshot();
        if predicate(&snap) {
            return snap;
        }
        assert!(Instant::now() < until, "host update timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn seed() -> (tempfile::TempDir, Arc<Host>) {
    let root = tempfile::tempdir().unwrap();
    let local = config(&root, "local");
    let host = Arc::new(Host::start(local.clone()).unwrap());
    let db = SynraDb::open(&local.directory.join(DB_FILE_NAME)).unwrap();
    for name in ["A", "C", "D", "E"] {
        let row = Paired {
            device_id: DeviceId::new().to_string(),
            display_name: name.into(),
            platform: "android".into(),
            features: "[]".into(),
            address: None,
            paired_at_ms: 123,
        };
        db.record_seen_device(&Seen {
            device_id: row.device_id.clone(),
            display_name: row.display_name.clone(),
            platform: row.platform.clone(),
            source: "broadcast".into(),
            seen_at_ms: 100,
        })
        .unwrap();
        if name == "A" {
            db.pair_device(&row).unwrap();
        }
        if name == "C" {
            db.block_device(&row).unwrap();
        }
    }
    host.retry_devices().unwrap();
    wait(&host, |s| {
        s.devices.len() == 4 && s.seen_devices().count() == 2
    });
    (root, host)
}

#[test]
fn filtered_clear_protects_relationships_and_nearby_devices_after_reload() {
    let (root, host) = seed();
    let peer = Host::start(config(&root, "B")).unwrap();
    host.discover_local(&peer).unwrap();
    let snapshot = wait(&host, |s| s.devices.len() == 5 && !s.nearby.is_empty());
    let mut list = Devices::default();
    list.update(snapshot.devices.clone(), snapshot.nearby.clone());
    list.set_filter(Filter::Paired);
    list.search("A");
    assert_eq!(list.len(), 1);
    let review = SeenHistory::capture(&snapshot).unwrap();
    assert_eq!(review.count(), 2);
    host.clear_seen_history(&review).unwrap();
    assert!(host.clear_seen_history(&review).is_err());
    let after = wait(&host, |s| s.devices.len() == 3);
    assert!(after.nearby.contains(&peer.snapshot().local_id));
    assert_eq!(after.paired_count, 1);
    assert!(after.devices.iter().any(|d| d.blocked));
    host.shutdown(Duration::from_secs(5)).unwrap();
    let restarted = Host::start(config(&root, "local")).unwrap();
    assert!(
        restarted
            .snapshot()
            .devices
            .iter()
            .all(|d| !matches!(d.display_name.as_str(), "D" | "E"))
    );
    assert_ne!(restarted.snapshot().epoch, snapshot.epoch);
    assert!(!review.matches(&restarted.snapshot()));
}

#[test]
fn single_remove_binds_the_clicked_row_not_the_selection() {
    let (_root, host) = seed();
    let snapshot = host.snapshot();
    let mut list = Devices::default();
    list.update(snapshot.devices.clone(), snapshot.nearby.clone());
    list.set_filter(Filter::Seen);
    let keep = list.current().unwrap().device_id;
    let row = list.at(1).unwrap().clone();
    host.remove_relationship(
        row.device_id,
        &row.display_name,
        DeviceChange::RemoveHistory,
    )
    .unwrap();
    let next = wait(&host, |s| s.seen_devices().count() == 1);
    list.update(next.devices.clone(), next.nearby.clone());
    assert!(list.is_selected(keep));
    assert!(list.index_of(row.device_id).is_none());
}

#[test]
fn renamed_replaced_or_rediscovered_row_invalidates_review() {
    let (_root, host) = seed();
    for mutation in 0..3 {
        let snap = host.snapshot();
        let decision = SeenHistory::capture(&snap).unwrap();
        let mut next = (*snap).clone();
        let id = next.seen_devices().next().unwrap().device_id;
        let card = Arc::make_mut(&mut next.devices)
            .iter_mut()
            .find(|d| d.device_id == id)
            .unwrap();
        match mutation {
            0 => card.display_name.push('X'),
            1 => card.device_id = DeviceId::new(),
            _ => {
                Arc::make_mut(&mut next.nearby).insert(id);
            }
        }
        next.revision += 1;
        assert!(!decision.matches(&next));
        assert!(decision.matches(&snap));
    }
}

#[test]
fn real_scan_pair_decline_stale_approval_and_unpair() {
    use PairingAction::*;
    let root = tempfile::tempdir().unwrap();
    let a = Host::start(config(&root, "A")).unwrap();
    let b = Host::start(config(&root, "B")).unwrap();
    let from = a.snapshot();
    let to = b.snapshot();
    a.scan().unwrap();
    let scan = wait(&a, |s| s.scan.is_some()).scan.unwrap();
    a.cancel_scan(scan).unwrap();
    wait(&a, |s| s.scan.is_none());
    assert!(a.cancel_scan(scan).is_err());
    a.discover_local(&b).unwrap();
    wait(&a, |s| s.nearby.contains(&to.local_id));
    let offer = || {
        a.pairing(Start(to.local_id)).unwrap();
        let outgoing = wait(&a, |s| s.pairing.is_some());
        let incoming = wait(&b, |s| s.pairing.is_some());
        let Some(Pairing::Outgoing(out)) = &outgoing.pairing else {
            panic!()
        };
        let Some(Pairing::Incoming(ask)) = &incoming.pairing else {
            panic!()
        };
        assert_eq!(ask.code, out.code);
        assert_eq!(ask.peer, from.local_id);
        ask.id
    };
    let stale = offer();
    b.pairing(Decline(stale)).unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none());
    }
    let current = offer();
    assert!(b.pairing(Accept(stale)).is_err());
    b.pairing(Accept(current)).unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none() && s.paired_count == 1);
    }
    a.remove_relationship(to.local_id, &to.local_name, DeviceChange::Forget)
        .unwrap();
    wait(&a, |s| s.paired_count == 0);
    wait(&b, |s| s.paired_count == 0);
    let next = offer();
    b.pairing(Accept(next)).unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none() && s.paired_count == 1);
    }
}
