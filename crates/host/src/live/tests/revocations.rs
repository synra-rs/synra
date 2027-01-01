use super::*;

fn database(dir: &tempfile::TempDir, name: &str) -> Result<SynraDb> {
    Ok(SynraDb::open(
        &dir.path().join(name).join(synra_store::DB_FILE_NAME),
    )?)
}

#[test]
fn forget_offline_survives_restart_and_does_not_remove_a_new_channel() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let sender = a.snapshot().local_id;
    let peer = b.snapshot().local_id;
    a.shutdown(LIMIT)?;
    let offline = Host::start(profile(&dir, "sender"))?;
    assert!(offline.snapshot().nearby.is_empty());
    offline.forget_test_peer(peer)?;
    offline.shutdown(LIMIT)?;
    let db = database(&dir, "sender")?;
    assert!(db.channel_keys(&peer.to_string())?.is_none());
    let (receipt, packet) = db.pending_revocation(&peer.to_string())?.unwrap();
    assert!(paired(sender)(&b.snapshot()));

    let a = Host::start(profile(&dir, "sender"))?;
    discover(&a, &b)?;
    wait(&b, |s| s.paired_count == 0);
    let (_, ask) = prompt(&a, &b)?;
    b.pairing(Accept(ask))?;
    wait(&a, paired(peer));
    wait(&b, paired(sender));
    assert!(db.pending_revocations()?.is_empty());

    let kernel = a.running.lock().as_ref().unwrap().state.kernel.clone();
    let address = kernel
        .lock()
        .recent_address(peer, synra_store::sqlite::now_ms())
        .unwrap();
    assert!(!synra_core::listener::revocation::deliver(
        &kernel, address, peer, &receipt, &packet
    ));
    assert!(database(&dir, "receiver")?.is_paired_with(&sender.to_string())?);

    b.forget_test_peer(sender)?;
    wait(&a, |s| s.paired_count == 0);
    Ok(())
}

#[test]
fn one_sided_legacy_pairing_requires_fresh_consent_and_keeps_old_channel_on_decline() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let sender = a.snapshot().local_id;
    let receiver = b.snapshot().local_id;
    let db = database(&dir, "receiver")?;
    let old = db.channel_keys(&sender.to_string())?.unwrap();
    // Reproduce an old client that erased only its local pairing.
    database(&dir, "sender")?.unpair_device(&receiver.to_string())?;
    a.retry_devices()?;
    wait(&a, |s| s.paired_count == 0);
    let (_, ask) = prompt(&a, &b)?;
    assert!(matches!(&b.snapshot().pairing, Some(Pairing::Incoming(p)) if p.replacing.is_some()));
    b.pairing(Decline(ask))?;
    wait(&a, |s| s.pairing.is_none());
    wait(&b, paired(sender));
    assert!(db.channel_keys(&sender.to_string())? == Some(old));

    let (_, next) = prompt(&a, &b)?;
    assert!(b.pairing(Accept(ask)).is_err());
    b.pairing(Accept(next))?;
    wait(&a, paired(receiver));
    wait(&b, paired(sender));
    assert!(
        db.channel_keys(&sender.to_string())?
            .is_some_and(|keys| keys != old)
    );
    a.forget_test_peer(receiver)?;
    wait(&b, |s| s.paired_count == 0);
    Ok(())
}

#[test]
fn immediate_repair_serializes_with_the_pending_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let sender = a.snapshot().local_id;
    let receiver = b.snapshot().local_id;
    a.forget_test_peer(receiver)?;
    let (_, ask) = prompt(&a, &b)?;
    assert!(matches!(&b.snapshot().pairing, Some(Pairing::Incoming(p)) if p.replacing.is_none()));
    b.pairing(Accept(ask))?;
    wait(&a, paired(receiver));
    wait(&b, paired(sender));
    Ok(())
}

#[test]
fn block_during_repair_survives_a_late_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let sender = a.snapshot().local_id;
    let receiver = b.snapshot().local_id;
    let db = database(&dir, "sender")?;
    let id = receiver.to_string();
    let keys = db.channel_keys(&id)?.unwrap();
    // Delay delivery until after the user blocks the requesting peer.
    assert!(synra_core::listener::revocation::enqueue(
        &db, sender, receiver, &keys
    )?);
    let (receipt, packet) = db.pending_revocation(&id)?.unwrap();
    a.retry_devices()?;
    wait(&a, |s| s.paired_count == 0);
    let (_, ask) = prompt(&a, &b)?;
    b.pairing(Block(ask))?;
    wait(&b, |s| {
        s.devices.iter().any(|d| d.device_id == sender && d.blocked)
    });
    let kernel = a.running.lock().as_ref().unwrap().state.kernel.clone();
    let address = kernel
        .lock()
        .recent_address(receiver, synra_store::sqlite::now_ms())
        .unwrap();
    assert!(!synra_core::listener::revocation::deliver(
        &kernel, address, receiver, &receipt, &packet
    ));
    assert!(
        database(&dir, "receiver")?
            .paired_device(&sender.to_string())?
            .unwrap()
            .blocked
    );
    Ok(())
}
