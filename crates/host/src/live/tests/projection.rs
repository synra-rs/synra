use super::*;
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::Paired};

#[test]
fn failed_device_reads_are_distinct_from_empty_results_and_retry_without_a_scan() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "retry");
    let path = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    let db = SynraDb::open(&path)?;
    let mut row = Paired {
        device_id: DeviceId::new().to_string(),
        display_name: "Phone".into(),
        platform: "ios".into(),
        features: "[]".into(),
        address: None,
        paired_at_ms: 123,
    };
    db.pair_device(&row)?;
    host.retry_devices()?;
    let first = wait(&host, |s| s.paired_count == 1);
    assert!(!first.devices_unavailable());
    row.device_id = "invalid".into();
    db.pair_device(&row)?;
    host.retry_devices()?;
    let failed = wait(&host, Snapshot::devices_unavailable);
    assert!(failed.devices.is_empty() && failed.nearby.is_empty());
    assert!(failed.devices_revision > first.devices_revision);
    assert_eq!(failed.paired_count, 0);
    db.unpair_device(&row.device_id)?;
    host.retry_devices()?;
    let restored = wait(&host, |s| !s.devices_unavailable() && s.paired_count == 1);
    assert_eq!(first.devices, restored.devices);
    assert!(restored.scan.is_none());
    assert!(restored.devices_revision > failed.devices_revision);
    host.retry_devices()?;
    let same = wait(&host, |s| s.revision > restored.revision);
    assert_eq!(same.devices_revision, restored.devices_revision);
    Ok(())
}
