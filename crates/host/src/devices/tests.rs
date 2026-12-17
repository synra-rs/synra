use super::*;
use synra_store::{Paired, Seen};

#[test]
fn reads_real_store_without_turning_a_block_into_a_pairing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.db");
    let mut db = SynraDb::open(&path)?;
    db.migrate()?;
    let peer = Paired {
        device_id: DeviceId::new().to_string(),
        display_name: "Windows".into(),
        platform: "windows".into(),
        features: "[]".into(),
        address: None,
        paired_at_ms: 12,
    };
    let mut seen = Seen {
        device_id: peer.device_id.clone(),
        display_name: "旧记录".into(),
        platform: "windows".into(),
        seen_at_ms: 10,
        source: "udp".into(),
    };
    db.block_device(&peer)?;
    db.record_seen_device(&seen)?;
    db.pair_device(&Paired {
        device_id: DeviceId::new().to_string(),
        display_name: "Z".into(),
        ..peer
    })?;
    seen.device_id = DeviceId::new().to_string();
    db.record_seen_device(&seen)?;
    drop(db);
    let before = std::fs::read(&path)?;
    let devices = Catalog::Snapshot(path.clone()).load(&AtomicBool::new(false))?;
    assert_eq!(devices.len(), 3);
    assert_eq!(devices[0].display_name, "Z");
    assert!(devices[0].paired);
    assert!(devices[1].blocked && !devices[1].paired);
    assert!(!devices[2].paired && !devices[2].blocked);
    assert_eq!(before, std::fs::read(path)?);
    Ok(())
}

#[test]
fn missing_snapshot_is_not_created_or_replaced_by_sample_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.db");
    assert!(
        Catalog::Snapshot(path.clone())
            .load(&AtomicBool::new(false))
            .is_err()
    );
    assert!(!path.exists());
}

#[test]
fn cancellation_and_sample_limit_are_enforced() {
    assert!(Catalog::Sample(1).load(&AtomicBool::new(true)).is_err());
    assert!(
        Catalog::Sample(10_001)
            .load(&AtomicBool::new(false))
            .is_err()
    );
    assert_eq!(
        Catalog::Sample(10_000)
            .load(&AtomicBool::new(false))
            .unwrap()
            .len(),
        10_000
    );
}
