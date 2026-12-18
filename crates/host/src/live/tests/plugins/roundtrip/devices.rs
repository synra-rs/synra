use super::*;
use synra_store::{Paired, sqlite::now_ms};

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn optional_imports_do_not_grant_device_access_even_if_the_guest_skips_env_can() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut manifest: Value = serde_json::from_str(MANIFEST)?;
    let list = manifest["capabilities"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["cap"] == "device:list")
        .unwrap();
    list["optional"] = json!(true);
    let package = package_guest(dir.path(), &manifest.to_string())?;
    let (a, b) = hosts(&dir)?;
    let guest = run(&a, install(&a, &package)?, "device:list")?;
    let permission = guest
        .capabilities
        .iter()
        .find(|cap| cap.name == "device:list")
        .unwrap();
    assert!(permission.optional && !permission.granted);
    let answer = a.invoke_plugin(guest.key.clone(), "targets", json!({}))?;
    let audit = a.plugin_activity(guest.key, 0)?;
    assert!(audit.rows.iter().any(|row| {
        row.capability == "device:list" && row.outcome == Some(crate::AuditOutcome::Denied)
    }));
    assert_eq!(answer, json!({"error":"capabilityDenied"}));
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

pub(super) fn peer(platform: &str) -> Paired {
    Paired {
        device_id: DeviceId::new().to_string(),
        display_name: platform.to_owned(),
        platform: platform.to_owned(),
        features: "[]".into(),
        address: Some("192.0.2.11:32101".into()),
        paired_at_ms: now_ms(),
    }
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn guest_lists_device_kinds_and_observes_pairing_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let config = profile(&dir, "mobile-list");
    let database = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    let guest = run(&host, install(&host, &package)?, "none")?;
    let list = || host.invoke_plugin(guest.key.clone(), "targets", json!({}));
    assert_eq!(list()?, json!({}));

    let db = SynraDb::open(&database)?;
    let phone = peer("android");
    let tablet = peer("ios");
    let desktop = peer("desktop");
    let server = peer("headless");
    for row in [&phone, &tablet, &desktop, &server, &peer("unknown")] {
        db.pair_device(row)?;
    }
    let target = |kind: &str, platform: &str| json!({"kind":kind, "name":platform, "platform":platform, "online":false});
    let mut expected = json!({});
    expected[&phone.device_id] = target("mobile", "android");
    expected[&tablet.device_id] = target("mobile", "ios");
    expected[&desktop.device_id] = target("desktop", "desktop");
    expected[&server.device_id] = target("headless", "headless");
    assert_eq!(list()?, expected);

    db.block_device(&phone)?;
    assert!(db.unpair_device(&tablet.device_id)?);
    assert_eq!(
        list()?,
        json!({
            (desktop.device_id): target("desktop", "desktop"),
            (server.device_id): target("headless", "headless")
        })
    );
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn guest_can_recover_from_bad_data_and_loses_device_access_on_live_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let config = profile(&dir, "read-failures");
    let database = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    let guest = run(&host, install(&host, &package)?, "none")?;
    let list = || host.invoke_plugin(guest.key.clone(), "targets", json!({}));
    let db = SynraDb::open(&database)?;
    let mut bad = peer("android");
    bad.device_id = "broken-row".into();
    db.pair_device(&bad)?;
    assert_eq!(list()?, json!({"error":"storageFailed"}));
    assert!(db.unpair_device(&bad.device_id)?);
    assert_eq!(list()?, json!({}));

    // Simulate another writer changing the decision while the instance is still loaded.
    db.pair_device(&peer("ios"))?;
    let mut current = guest.key.clone();
    let id = current.id.as_str();
    let digest = db
        .plugin_grants(id)?
        .first()
        .unwrap()
        .manifest_digest
        .clone();
    db.record_grants(id, &[("device:list".to_owned(), false)], now_ms(), &digest)?;
    assert!(list().is_err(), "stale action key must be rejected");
    current.revision = db.plugin_authority(id)?.unwrap().revision;
    let after = host.invoke_plugin(current, "targets", json!({}))?;
    assert_eq!(after, json!({"error":"capabilityDenied"}));
    Ok(())
}
