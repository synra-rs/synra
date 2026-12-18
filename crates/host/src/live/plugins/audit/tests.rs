use super::*;
use synra_capability::Capability;
use synra_protocol::PluginId;

#[test]
fn saturated_sink_never_blocks_the_guest_and_reports_one_gap() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = SynraDb::open(&root.path().join("test.db"))?;
    db.migrate()?;
    let journal = Journal::new();
    let trail = Trail::new(&db, journal.clone());
    let entry = AuditEntry::new(
        now_ms(),
        PluginId::try_from("@example/test".to_owned()).unwrap(),
        Capability::parse("device:list")?,
        AuditOutcome::Denied,
        None,
    );
    let record = trail.sink();
    for _ in 0..CAPACITY + 4 {
        record(&entry);
    }
    assert_eq!(trail.pending.len(), CAPACITY);
    assert_eq!(db.audit_count()?, 0);
    assert!(trail.status.incomplete.load(Ordering::Relaxed));
    assert_eq!(
        journal
            .after(0)
            .iter()
            .filter(|e| e.event == Event::AuditLost)
            .count(),
        1
    );
    Ok(())
}
