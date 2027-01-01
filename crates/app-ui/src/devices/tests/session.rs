use super::*;
use std::time::Instant;
use synra_host::{HostConfig, Network, RequestId};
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
    let mut state = State::new(wait(&host, |s| {
        s.devices.len() == 5 && !s.nearby.is_empty()
    }));
    state.list.set_filter(Filter::Paired);
    state.list.search("A");
    assert_eq!(state.list.len(), 1);
    let review = state.review_for(None).unwrap();
    assert!(matches!(&review, Review::All(rows) if rows.count()==2));
    let command = Command::Change(review);
    let id = state.begin(&command).unwrap();
    assert!(state.begin(&command).is_none());
    let epoch = state.snap.epoch;
    command.execute(&host, epoch).unwrap();
    assert!(!state.finish(RequestId::new(), id));
    assert!(!state.finish(epoch, RequestId::new()));
    assert!(state.finish(epoch, id));
    assert!(!state.finish(epoch, id));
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
    assert!(Command::Scan.execute(&restarted, epoch).is_err());
}

#[test]
fn single_remove_binds_the_clicked_row_not_the_selection() {
    let (_root, host) = seed();
    let mut state = State::new(host.snapshot());
    state.list.set_filter(Filter::Seen);
    let keep = state.list.current().unwrap().device_id;
    let remove = state.list.at(1).unwrap().device_id;
    let review = state.review_for(Some(remove)).unwrap();
    Command::Change(review)
        .execute(&host, state.snap.epoch)
        .unwrap();
    state.refresh(wait(&host, |s| s.seen_devices().count() == 1));
    assert!(state.list.is_selected(keep));
    assert!(state.list.index_of(remove).is_none());
}

#[test]
fn renamed_replaced_or_rediscovered_row_invalidates_review() {
    let (_root, host) = seed();
    for mutation in 0..3 {
        let mut state = State::new(host.snapshot());
        state.review = state.review_for(None);
        let mut next = (*state.snap).clone();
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
        assert!(state.refresh(Arc::new(next)));
        assert!(state.review.is_none());
        assert!(!state.refresh(host.snapshot()));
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
    Command::Scan.execute(&a, from.epoch).unwrap();
    let scan = wait(&a, |s| s.scan.is_some()).scan.unwrap();
    Command::CancelScan(scan).execute(&a, from.epoch).unwrap();
    wait(&a, |s| s.scan.is_none());
    assert!(Command::CancelScan(scan).execute(&a, from.epoch).is_err());
    a.discover_local(&b).unwrap();
    wait(&a, |s| s.nearby.contains(&to.local_id));
    let offer = || {
        Command::Pair(Start(to.local_id))
            .execute(&a, from.epoch)
            .unwrap();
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
    Command::Pair(Decline(stale)).execute(&b, to.epoch).unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none());
    }
    let current = offer();
    assert!(Command::Pair(Accept(stale)).execute(&b, to.epoch).is_err());
    Command::Pair(Accept(current))
        .execute(&b, to.epoch)
        .unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none() && s.paired_count == 1);
    }
    let state = State::new(a.snapshot());
    let target = state.review_for(Some(to.local_id)).unwrap();
    Command::Change(target).execute(&a, from.epoch).unwrap();
    wait(&a, |s| s.paired_count == 0);
    wait(&b, |s| s.paired_count == 0);
    let next = offer();
    Command::Pair(Accept(next)).execute(&b, to.epoch).unwrap();
    for host in [&a, &b] {
        wait(host, |s| s.pairing.is_none() && s.paired_count == 1);
    }
}
