//! Hold the receiver's status read, leaving the caller's plugin runtime free to change.
use super::*;
use synra_store::sqlite::now_ms;

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn a_slow_peer_does_not_block_actions_or_override_a_new_target() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let c = Host::start(profile(&dir, "another"))?;
    discover(&a, &c)?;
    let (_, ask) = prompt(&a, &c)?;
    c.pairing(Accept(ask))?;
    wait(&a, paired(c.snapshot().local_id));
    wait(&c, paired(a.snapshot().local_id));
    let package = prepare(dir.path())?;
    let key = run(&a, install(&a, &package)?, "none")?.key;
    let caller = state(&a);
    let remote = state(&b);
    let slow = b.snapshot().local_id;
    let selected = c.snapshot().local_id;
    let barrier = remote.db.lock();
    let old = begin(&a, &key, slow, None)?;
    let new = begin(&a, &key, selected, None)?;
    reply(&a, selected, new, json!({"status":"missing"}))?;
    drop(barrier);
    caller.outbound_workers.lock().join(LIMIT)?;
    assert!(caller.events.missing_peer(&key.id, old).is_err());
    assert_eq!(caller.events.missing_peer(&key.id, new)?, selected);
    assert_eq!(caller.events.report().delivered, 1);
    a.forget_test_peer(selected)?;
    assert!(caller.events.missing_peer(&key.id, new).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn revocation_and_reenable_each_invalidate_inflight_replies() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let package = prepare(dir.path())?;
    let key = run(&a, install(&a, &package)?, "none")?.key;
    let caller = state(&a);
    let remote = state(&b);
    let barrier = remote.db.lock();
    let old = begin(&a, &key, peer, None)?;
    a.manage_plugin(Disable(key.clone()))?;
    let stopped = card(&a, |p| !p.enabled);
    a.manage_plugin(Enable(stopped.key))?;
    let replacement = card(&a, |p| p.active);
    drop(barrier);
    caller.outbound_workers.lock().join(LIMIT)?;
    assert!(caller.events.missing_peer(&key.id, old).is_err());

    let barrier = remote.db.lock();
    let revoked = begin(&a, &replacement.key, peer, None)?;
    let db = SynraDb::open(&dir.path().join("sender").join(DB_FILE_NAME))?;
    let digest = db
        .plugin_grants(ORIGINAL)?
        .first()
        .unwrap()
        .manifest_digest
        .clone();
    db.record_grants(
        ORIGINAL,
        &[("device:list".to_owned(), false)],
        now_ms(),
        &digest,
    )?;
    drop(barrier);
    caller.outbound_workers.lock().join(LIMIT)?;
    assert!(caller.events.missing_peer(&key.id, revoked).is_err());
    assert_eq!(caller.events.report().delivered, 0);
    assert!(db.storage_get(ORIGINAL, "peer-status")?.is_none());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn an_unanswered_request_is_a_timeout_and_never_an_installation_offer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let package = prepare(dir.path())?;
    let key = run(&a, install(&a, &package)?, "none")?.key;
    let caller = state(&a);
    let remote = state(&b);
    let barrier = remote.db.lock();
    let ticket = begin(&a, &key, peer, None)?;
    caller
        .outbound_workers
        .lock()
        .join(Duration::from_secs(9))?;
    drop(barrier);
    reply(&a, peer, ticket, json!({"error":"timeout"}))?;
    assert!(caller.events.missing_peer(&key.id, ticket).is_err());
    Ok(())
}
