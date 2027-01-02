use super::*;
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::Paired};

fn phone() -> Paired {
    Paired {
        device_id: DeviceId::new().to_string(),
        display_name: "Phone".into(),
        platform: "ios".into(),
        features: "[]".into(),
        address: None,
        paired_at_ms: 123,
    }
}

#[test]
fn a_status_change_does_not_query_devices_or_look_like_progress() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "status"))?;
    let before = wait(&host, |s| s.plugins.ready);
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let sim = state.simulation.as_ref().unwrap();
    *sim.after_device_read.lock() = Some(Box::new(|| {}));
    state.report(Event::ClipboardWritten);
    let next = wait(&host, |s| s.notice == Some(Event::ClipboardWritten));
    assert!(sim.after_device_read.lock().take().is_some());
    assert!(!next.only_progress_since(&before));
    assert_eq!(before.devices_revision, next.devices_revision);
    Ok(())
}

#[test]
fn clear_history_rechecks_the_reviewed_set_and_keeps_live_relationships() -> Result<()> {
    use crate::directory::SeenHistory;
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "sender"))?;
    let peer = Host::start(profile(&dir, "receiver"))?;
    discover(&host, &peer)?;
    let db = SynraDb::open(&profile(&dir, "sender").directory.join(DB_FILE_NAME))?;
    let [paired, blocked, first, second] = [phone(), phone(), phone(), phone()];
    for row in [&paired, &blocked, &first, &second] {
        db.record_seen_device(&synra_store::Seen {
            device_id: row.device_id.clone(),
            display_name: row.display_name.clone(),
            platform: row.platform.clone(),
            source: "broadcast".into(),
            seen_at_ms: 100,
        })?;
    }
    db.pair_device(&paired)?;
    host.retry_devices()?;
    let before = wait(&host, |s| s.devices.len() == 5 && s.paired_count == 1);
    let stale = SeenHistory::capture(&before).unwrap();
    assert_eq!(stale.count(), 3);
    db.block_device(&blocked)?;
    host.retry_devices()?;
    let updated = wait(&host, |s| s.devices.iter().any(|d| d.blocked));
    assert!(host.clear_seen_history(&stale).is_err());
    assert_eq!(db.seen_devices()?.len(), 5);
    let history = SeenHistory::capture(&updated).unwrap();
    assert_eq!(history.count(), 2);
    host.clear_seen_history(&history)?;
    let after = wait(&host, |s| s.devices.len() == 3);
    assert!(SeenHistory::capture(&after).is_none());
    assert!(after.nearby.contains(&peer.snapshot().local_id));
    assert!(db.seen_device(&paired.device_id)?.is_some());
    assert!(db.seen_device(&blocked.device_id)?.is_some());
    assert!(db.seen_device(&first.device_id)?.is_none());
    assert!(db.seen_device(&second.device_id)?.is_none());
    Ok(())
}

#[test]
fn failed_device_reads_are_distinct_from_empty_results_and_retry_without_a_scan() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "retry");
    let path = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    let db = SynraDb::open(&path)?;
    let mut row = phone();
    db.pair_device(&row)?;
    host.retry_devices()?;
    let first = wait(&host, |s| s.paired_count == 1);
    assert!(!first.devices_unavailable());
    row.device_id = "invalid".into();
    db.pair_device(&row)?;
    host.retry_devices()?;
    let failed = wait(&host, Snapshot::devices_unavailable);
    assert!(failed.devices.is_empty() && failed.nearby.is_empty());
    assert!(failed.devices_revision > first.devices_revision);
    assert_eq!(failed.paired_count, 0);
    host.scan()?;
    let scanning = wait(&host, |s| s.scan.is_some());
    assert!(scanning.devices_unavailable());
    host.cancel_scan(scanning.scan.unwrap())?;
    wait(&host, |s| s.scan.is_none());
    db.unpair_device(&row.device_id)?;
    host.retry_devices()?;
    let restored = wait(&host, |s| !s.devices_unavailable() && s.paired_count == 1);
    assert_eq!(first.devices, restored.devices);
    assert!(restored.scan.is_none());
    assert!(restored.devices_revision > failed.devices_revision);
    host.retry_devices()?;
    let same = wait(&host, |s| s.revision > restored.revision);
    assert_eq!(same.devices_revision, restored.devices_revision);
    Ok(())
}

#[test]
fn a_bad_device_row_on_cold_start_keeps_identity_and_retry_available() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "cold-start");
    let host = Host::start(config.clone())?;
    let identity = host.snapshot().local_id;
    host.shutdown(LIMIT)?;
    let db = SynraDb::open(&config.directory.join(DB_FILE_NAME))?;
    let mut phone = phone();
    let id = phone.device_id.clone();
    db.pair_device(&phone)?;
    phone.device_id = "invalid".into();
    db.pair_device(&phone)?;

    let restarted = Host::start(config)?;
    let initial = restarted.snapshot();
    assert_eq!(initial.local_id, identity);
    assert!(initial.devices_unavailable());
    assert!(initial.devices.is_empty() && initial.nearby.is_empty());
    assert!(initial.pairing.is_none());
    assert!(
        restarted
            .diagnostics()
            .after(0)
            .iter()
            .any(|e| e.event == Event::DeviceRead)
    );

    db.unpair_device(&phone.device_id)?;
    restarted.retry_devices()?;
    let current = wait(&restarted, |s| !s.devices_unavailable());
    assert_eq!(current.epoch, initial.epoch);
    assert_eq!(current.paired_count, 1);
    assert_eq!(current.devices[0].device_id.to_string(), id);
    assert!(current.scan.is_none());
    restarted.shutdown(LIMIT)
}

#[test]
fn updates_during_a_read_coalesce_and_the_slow_consumer_sees_the_final_database() -> Result<()> {
    use std::sync::mpsc;

    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "overlap");
    let db_path = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config.clone())?;
    let original = wait(&host, |s| s.plugins.ready);
    let slow = host.subscribe();
    let db = SynraDb::open(&db_path)?;
    let first = phone();
    let second = phone();
    db.pair_device(&first)?;

    // Pause after reading the rows, before publication. A subscriber joining
    // here must get a consistent baseline and not miss the following updates.
    let (entered, ready) = mpsc::channel();
    let (resume, hold) = mpsc::channel();
    {
        let live = host.running.lock();
        let sim = live.as_ref().unwrap().state.simulation.as_ref().unwrap();
        *sim.after_device_read.lock() = Some(Box::new(move || {
            entered.send(()).unwrap();
            let _ = hold.recv_timeout(LIMIT);
        }));
    }
    host.retry_devices()?;
    ready.recv_timeout(LIMIT)?;
    let joining = host.subscribe();
    assert_eq!(joining.try_recv()?.revision, original.revision);
    db.unpair_device(&first.device_id)?;
    db.pair_device(&second)?;
    for _ in 0..3 {
        host.retry_devices()?;
    }
    resume.send(())?;

    let current = wait(&host, |s| {
        s.devices
            .iter()
            .any(|d| d.device_id.to_string() == second.device_id)
    });
    assert_eq!(current.paired_count, 1);
    assert!(current.revision >= original.revision + 2);
    for updates in [&slow, &joining] {
        assert_eq!(updates.len(), 1);
        assert!(Arc::ptr_eq(&updates.try_recv()?, &current));
    }
    host.shutdown(LIMIT)?;
    let restarted = Host::start(config)?;
    let restored = restarted.snapshot();
    assert_ne!(current.epoch, restored.epoch);
    assert_eq!(current.devices, restored.devices);
    restarted.shutdown(LIMIT)
}
