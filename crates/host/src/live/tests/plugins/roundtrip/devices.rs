use super::*;
use synra_store::{Paired, sqlite::now_ms};

fn peer(platform: &str) -> Paired {
    Paired {
        device_id: DeviceId::new().to_string(),
        display_name: platform.to_owned(),
        platform: platform.to_owned(),
        features: "[]".into(),
        address: None,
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
    let mut expected = json!({});
    expected[&phone.device_id] = json!("mobile");
    expected[&tablet.device_id] = json!("mobile");
    expected[&desktop.device_id] = json!("desktop");
    expected[&server.device_id] = json!("headless");
    assert_eq!(list()?, expected);

    db.block_device(&phone)?;
    assert!(db.unpair_device(&tablet.device_id)?);
    assert_eq!(
        list()?,
        json!({
            (desktop.device_id): "desktop",
            (server.device_id): "headless"
        })
    );
    Ok(())
}
