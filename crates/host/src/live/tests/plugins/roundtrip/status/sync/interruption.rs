//! Exercise a live offer after the sender has already consumed the confirmation.
use super::*;
use std::sync::mpsc;
use synra_store::sqlite::now_ms;

fn interrupt(change: impl FnOnce(&Host, &Host, PluginKey) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = run(&a, install(&a, &prepare(dir.path())?)?, "none")?.key;
    let plan = a.plan_sync_to(key.clone(), b.snapshot().local_id)?;
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || tx.send(plan.confirm()));
    let offered = wait(&b, |s| {
        s.transfers
            .iter()
            .any(|row| row.is_plugin() && row.status == TransferState::Pending)
    });
    let id = offered.transfers[0].id;
    change(&a, &b, key)?;
    assert_eq!(rx.recv_timeout(LIMIT)?, Err(SyncFailure::Stopped));
    worker.join().unwrap()?;
    let cancelled = wait(&b, |s| {
        s.transfers
            .iter()
            .any(|row| row.id == id && row.status == TransferState::Cancelled)
    });
    let row = &cancelled.transfers[0];
    assert_eq!(row.received, 0);
    assert!(row.saved_path.is_none() && cancelled.plugins.review.is_none());
    assert!(b.transfer(TransferAction::Accept(id)).is_err());
    assert!(b.manage_plugin(ReviewReceived(id)).is_err());
    assert!(!fs::read_dir(&state(&a).directory)?.any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".sync-")
    }));
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn removing_the_source_withdraws_a_live_offer() -> Result<()> {
    interrupt(|a, _, key| {
        a.manage_plugin(Disable(key))?;
        a.manage_plugin(Remove(card(a, |p| !p.enabled).key))?;
        wait(a, |s| s.plugins.installed.is_empty());
        Ok(())
    })
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn a_new_address_cannot_inherit_an_open_confirmation() -> Result<()> {
    interrupt(|a, b, _| {
        let peer = b.snapshot().local_id;
        let sender = state(a);
        let old = sender.kernel.lock().recent_address(peer, now_ms()).unwrap();
        let port = if old.port() == 47100 { 47101 } else { 47100 };
        let announcement = state(b).kernel.lock().local_peer().announcement(port);
        let mut kernel = sender.kernel.lock();
        kernel.heard(&announcement, old, now_ms());
        assert_ne!(kernel.recent_address(peer, now_ms()), Some(old));
        Ok(())
    })
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn a_goodbye_while_waiting_for_approval_stops_the_sender() -> Result<()> {
    interrupt(|a, b, _| {
        state(a)
            .kernel
            .lock()
            .went_offline(b.snapshot().local_id, now_ms());
        Ok(())
    })
}
