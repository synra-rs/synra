//! A stalled UI must neither gate host decisions nor replay stale prompts.
use super::super::plugins::{card, install};
use super::*;
use crate::{PluginAction::*, plugin_fixture};

#[test]
fn stalled_subscriber_gets_authoritative_approval_and_revocation_state() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let package = plugin_fixture(dir.path(), "@acme/note", "1.0.0", &[])?;
    let fresh = install(&b, &package)?;
    b.manage_plugin(Consent(fresh.key, vec![]))?;
    b.manage_plugin(Enable(
        card(&b, |p| p.key.id.as_str() == "@acme/note" && p.approved).key,
    ))?;
    let running = card(&b, |p| p.key.id.as_str() == "@acme/note" && p.active);

    let slow = b.subscribe();
    let before = slow.try_recv()?;
    let log = b.diagnostics();
    let start = log.coalesced_snapshots();
    let file = dir.path().join("pressure.dat");
    fs::write(&file, vec![0xa5; 1024 * 1024])?;
    let id = thread::scope(|scope| -> Result<_> {
        let send = scope.spawn(|| a.send_loopback_fixture(before.local_id, &file));
        let id = pending(&b).id;
        assert_eq!(slow.len(), 1);
        b.manage_plugin(Revoke(running.key))?;
        let revoked = card(&b, |p| !p.approved);
        assert!(!revoked.enabled && !revoked.active);
        b.transfer(Act::Accept(id))?;
        send.join().unwrap()?;
        until(&b, id, Received);
        Ok(id)
    })?;

    let latest = slow.try_recv()?;
    assert_eq!(latest.epoch, before.epoch);
    assert!(latest.revision > before.revision + 1);
    assert!(!latest.only_progress_since(&before));
    assert!(log.coalesced_snapshots() > start);
    assert!(latest.has_new_receipt_since(&before));
    let row = latest.transfers.iter().find(|r| r.id == id).unwrap();
    assert_eq!(row.status, Received);
    assert_eq!(row.received, row.total);
    assert!(
        latest
            .plugins
            .installed
            .iter()
            .any(|p| p.key.id.as_str() == "@acme/note" && !p.approved)
    );
    assert!(Arc::ptr_eq(&latest.plugins, &b.snapshot().plugins));
    assert!(b.transfer(Act::Accept(id)).is_err());
    Ok(())
}
