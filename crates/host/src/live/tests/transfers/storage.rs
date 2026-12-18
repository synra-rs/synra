//! A successful digest alone must never make the sender believe a file was saved.
use super::*;
use synra_core::SessionError;
use synra_protocol::session::TransferAbortReason;

#[test]
fn blocked_publication_aborts_without_overwriting_and_retry_succeeds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let baseline = b.snapshot();
    let peer = baseline.local_id;
    let inbox = dir.path().join("receiver/inbox");
    let source = dir.path().join("note.txt");
    fs::write(&source, "verified but not yet published")?;
    fs::create_dir_all(&inbox)?;
    thread::scope(|scope| -> Result<()> {
        let sender = scope.spawn(|| a.send_loopback_fixture(peer, &source));
        let id = pending(&b).id;
        // A nonempty directory vetoes the final rename on both Windows and Unix.
        let occupied = inbox.join(format!("received-{id}"));
        fs::create_dir(&occupied)?;
        let marker = occupied.join("keep");
        fs::write(&marker, "existing data")?;
        b.transfer(Act::Accept(id))?;
        let error = sender.join().unwrap().unwrap_err();
        assert!(
            matches!(
                error.downcast_ref::<SessionError>(),
                Some(SessionError::Aborted {
                    reason: TransferAbortReason::IoError
                })
            ),
            "{error:#}"
        );
        let failed = wait(&b, |s| {
            s.transfers.iter().any(|t| t.id == id && !t.status.active())
        });
        let row = failed.transfers.iter().find(|t| t.id == id).unwrap();
        assert!(matches!(row.status, StorageFailed | WriteDenied));
        assert_eq!(row.received, row.total);
        assert!(row.saved_path.is_none());
        assert!(!failed.has_new_receipt_since(&baseline));
        assert_eq!(fs::read_to_string(marker)?, "existing data");
        assert_eq!(fs::read_dir(&inbox)?.count(), 1);
        assert!(b.saved_file_page(None)?.0.is_empty());
        assert!(b.transfer(Act::Accept(id)).is_err());

        let retry = scope.spawn(|| a.send_loopback_fixture(peer, &source));
        let fresh = pending(&b).id;
        assert_ne!(fresh, id);
        b.transfer(Act::Accept(fresh))?;
        retry.join().unwrap()?;
        let done = until(&b, fresh, Received);
        assert!(done.has_new_receipt_since(&failed));
        let (saved, more) = b.saved_file_page(None)?;
        assert!(!more && saved.len() == 1 && saved[0].id == fresh);
        assert_eq!(
            fs::read(b.saved_file_location(&saved[0])?)?,
            fs::read(&source)?
        );
        Ok(())
    })
}

#[test]
fn an_inbox_replaced_by_a_file_is_a_local_storage_failure() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let inbox = dir.path().join("receiver/inbox");
    let source = dir.path().join("sample.txt");
    fs::write(&source, "sample")?;
    fs::write(&inbox, "preserved")?;
    thread::scope(|scope| -> Result<()> {
        let sender = scope.spawn(|| a.send_loopback_fixture(peer, &source));
        let id = pending(&b).id;
        b.transfer(Act::Accept(id))?;
        assert!(sender.join().unwrap().is_err());
        let failed = until(&b, id, StorageFailed);
        assert!(failed.transfers[0].saved_path.is_none());
        assert_eq!(fs::read_to_string(&inbox)?, "preserved");
        Ok(())
    })
}
