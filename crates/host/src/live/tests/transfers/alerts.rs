use super::*;

fn receive(a: &Host, b: &Host, file: &Path) -> Result<Arc<Snapshot>> {
    let peer = b.snapshot().local_id;
    thread::scope(|scope| {
        let send = scope.spawn(|| a.send_loopback_fixture(peer, file));
        let id = pending(b).id;
        b.transfer(Act::Accept(id))?;
        send.join().unwrap()?;
        Ok(until(b, id, Received))
    })
}

#[test]
fn muted_receipts_are_saved_but_never_replayed_when_enabled() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let file = dir.path().join("empty.txt");
    fs::write(&file, "")?;
    let baseline = b.snapshot();
    assert!(baseline.notify_on_receive());
    b.set_notify_on_receive(false)?;
    wait(&b, |s| !s.notify_on_receive());
    let muted = receive(&a, &b, &file)?;
    assert!(!muted.has_new_receipt_since(&baseline));
    assert!(muted.transfers[0].saved_path.as_ref().unwrap().is_file());
    b.set_notify_on_receive(true)?;
    let enabled = wait(&b, Snapshot::notify_on_receive);
    assert!(!enabled.has_new_receipt_since(&muted));
    let first = receive(&a, &b, &file)?;
    let second = receive(&a, &b, &file)?;
    assert!(first.has_new_receipt_since(&enabled));
    assert!(second.has_new_receipt_since(&first));
    assert!(second.has_new_receipt_since(&baseline));
    b.set_notify_on_receive(false)?;
    let cleared = wait(&b, |s| !s.notify_on_receive());
    assert!(!cleared.has_new_receipt_since(&enabled));
    b.set_notify_on_receive(true)?;
    let restored = wait(&b, Snapshot::notify_on_receive);
    assert!(!restored.has_new_receipt_since(&enabled));
    Ok(())
}

#[test]
fn notification_setting_survives_restart_and_is_scoped_to_the_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "A"))?;
    a.set_notify_on_receive(false)?;
    a.shutdown(LIMIT)?;
    assert!(a.set_notify_on_receive(true).is_err());
    let restored = Host::start(profile(&dir, "A"))?;
    let other = Host::start(profile(&dir, "B"))?;
    assert!(!restored.snapshot().notify_on_receive());
    assert!(other.snapshot().notify_on_receive());
    restored.set_notify_on_receive(true)?;
    restored.shutdown(LIMIT)?;
    assert!(
        Host::start(profile(&dir, "A"))?
            .snapshot()
            .notify_on_receive()
    );
    Ok(())
}

#[test]
fn failed_write_keeps_alerts_enabled_until_a_successful_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let file = dir.path().join("receipt.txt");
    fs::write(&file, "recover")?;
    let state = b.running.lock().as_ref().unwrap().state.clone();
    let path = state.directory.join(synra_store::DB_FILE_NAME);
    let read_only = SynraDb::open_read_only(&path)?;
    let writable = std::mem::replace(&mut *state.db.lock(), read_only);
    let outcome = b.set_notify_on_receive(false);
    *state.db.lock() = writable;
    assert!(outcome.is_err());
    let before = b.snapshot();
    let done = receive(&a, &b, &file)?;
    assert!(done.notify_on_receive());
    assert!(done.has_new_receipt_since(&before));
    b.set_notify_on_receive(false)?;
    wait(&b, |s| !s.notify_on_receive());
    Ok(())
}
