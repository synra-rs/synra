//! Only a manifest declaring the local event has a reason to refresh the picker.
use super::*;
use synra_store::sqlite::now_ms;

fn watcher(root: &Path) -> Result<std::path::PathBuf> {
    let mut manifest: Value = serde_json::from_str(MANIFEST)?;
    manifest["capabilities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"cap":"event:subscribe:_synra.device.changed"}));
    manifest["handles"]
        .as_array_mut()
        .unwrap()
        .push(json!({"event":"_synra.device.changed"}));
    package_guest(root, &manifest.to_string())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn only_public_changes_wake_the_picker_and_revocation_stops_delivery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = watcher(dir.path())?;
    let config = profile(&dir, "picker");
    let database = config.directory.join(DB_FILE_NAME);
    let a = Host::start(config)?;
    let b = Host::start(profile(&dir, "phone"))?;
    let peer = b.snapshot().local_id;
    let plugin = run(&a, install(&a, &package)?, "none")?;
    let db = SynraDb::open(&database)?;
    let state = a.running.lock().as_ref().unwrap().state.clone();
    assert!(state.events.watches_devices());
    let picker = || -> Result<Value> {
        let stored = db.storage_get(ORIGINAL, "picker")?.unwrap();
        Ok(serde_json::from_str(&stored)?)
    };

    // Discovery alone cannot tell a plugin who is nearby.
    discover(&a, &b)?;
    let (_, incoming) = prompt(&a, &b)?;
    assert!(db.storage_get(ORIGINAL, "picker")?.is_none());
    b.pairing(Accept(incoming))?;
    wait(&a, paired(peer));
    until(&a, |_, events| events.delivered == 1);
    let read = || a.invoke_plugin(plugin.key.clone(), "targets", json!({}));
    let online = picker()?;
    assert_eq!(online, read()?);
    assert_eq!(online[peer.to_string()]["online"], true);

    state.kernel.lock().went_offline(peer, now_ms());
    state.invalidate();
    wait(&a, |s| !s.nearby.contains(&peer));
    until(&a, |_, events| events.delivered == 2);
    let offline = picker()?;
    assert_eq!(offline, read()?);
    assert_eq!(offline[peer.to_string()]["online"], false);

    discover(&a, &b)?;
    until(&a, |_, events| events.delivered == 3);
    assert_eq!(picker()?, online);

    let digest = db
        .plugin_grants(ORIGINAL)?
        .first()
        .unwrap()
        .manifest_digest
        .clone();
    db.record_grants(
        ORIGINAL,
        &[("device:list".into(), false)],
        now_ms(),
        &digest,
    )?;
    a.pairing(Forget(peer))?;
    until(&a, |_, events| events.refused == 1);
    let report = state.events.report();
    assert_eq!(report.delivered, 3);
    assert_eq!(
        report.recent.last().unwrap().error,
        Some(synra_protocol::ErrorCode::CapabilityDenied)
    );
    assert_eq!(picker()?, online, "a revoked guest must not be called");
    let mut current = plugin.key;
    current.revision = db.plugin_authority(ORIGINAL)?.unwrap().revision;
    a.manage_plugin(Disable(current))?;
    assert!(!state.events.watches_devices());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn recovery_compares_with_the_last_valid_list_even_if_every_peer_was_removed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "recovery");
    let database = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    run(&host, install(&host, &watcher(dir.path())?)?, "none")?;
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let db = SynraDb::open(&database)?;
    let phone = devices::peer("ios");
    db.pair_device(&phone)?;
    state.invalidate();
    until(&host, |_, events| events.delivered == 1);

    let mut corrupt = devices::peer("android");
    corrupt.device_id = "invalid".into();
    db.pair_device(&corrupt)?;
    state.invalidate();
    wait(&host, |s| {
        s.notice
            .as_deref()
            .is_some_and(|n| n.contains("无法读取设备资料"))
    });
    assert!(db.unpair_device(&phone.device_id)?);
    assert!(db.unpair_device(&corrupt.device_id)?);
    state.invalidate();
    until(&host, |_, events| events.delivered == 2);
    assert_eq!(db.storage_get(ORIGINAL, "picker")?.as_deref(), Some("{}"));
    Ok(())
}
