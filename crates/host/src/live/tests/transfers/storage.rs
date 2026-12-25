//! A successful digest alone must never make the sender believe a file was saved.
use super::*;

#[test]
fn blocked_publication_aborts_without_overwriting_and_retry_succeeds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let baseline = b.snapshot();
    let peer = baseline.local_id;
    let root = dir.path().join("receiver/plugin-files");
    let source = dir.path().join("note.txt");
    fs::write(&source, "verified but not yet published")?;
    let mut link = a.fixture_push(peer)?;
    let mut sender = fixture_sender(&source)?;
    let trace = TraceId::new();
    propose(&mut link, &sender, trace, now_ms())?;
    let id = pending(&b).id;
    b.transfer(Act::Accept(id))?;
    link.receive()?;
    send_blocks(&mut link, &mut sender, Instant::now() + LIMIT)?;

    // Only the index commit fails. All data blocks have already been acknowledged.
    let state = b.running.lock().as_ref().unwrap().state.clone();
    let db = state.directory.join(synra_store::DB_FILE_NAME);
    let writable = std::mem::replace(&mut *state.db.lock(), SynraDb::open_read_only(&db)?);
    synra_core::complete(&mut link, &sender, trace, now_ms())?;
    assert_eq!(
        synra_core::classify(&link.receive()?),
        Some(synra_core::Message::Abort)
    );
    let failed = until(&b, id, StorageFailed);
    *state.db.lock() = writable;
    assert!(!failed.has_new_receipt_since(&baseline));
    assert!(files(&root).is_empty());
    assert!(b.transfer(Act::Accept(id)).is_err());
    thread::scope(|scope| -> Result<()> {
        let retry = scope.spawn(|| a.send_loopback_fixture(peer, &source));
        let fresh = pending(&b).id;
        assert_ne!(fresh, id);
        b.transfer(Act::Accept(fresh))?;
        retry.join().unwrap()?;
        let done = until(&b, fresh, Received);
        assert!(done.has_new_receipt_since(&failed));
        assert_eq!(files(&root), vec![fs::read(&source)?]);
        Ok(())
    })
}

#[test]
fn a_storage_directory_replaced_by_a_file_is_a_local_storage_failure() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let vault = dir.path().join("receiver/plugin-files");
    let source = dir.path().join("sample.txt");
    fs::write(&source, "sample")?;
    fs::write(&vault, "preserved")?;
    thread::scope(|scope| -> Result<()> {
        let sender = scope.spawn(|| a.send_loopback_fixture(peer, &source));
        let id = pending(&b).id;
        b.transfer(Act::Accept(id))?;
        assert!(sender.join().unwrap().is_err());
        let failed = until(&b, id, StorageFailed);
        assert!(failed.transfers[0].saved_path.is_none());
        assert_eq!(fs::read_to_string(&vault)?, "preserved");
        Ok(())
    })
}
