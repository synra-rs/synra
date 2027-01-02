use super::*;
use synra_capability::Capability;
use synra_protocol::PluginId;

#[test]
fn worker_yields_after_one_batch_and_flush_drains_the_tail_in_order() -> Result<()> {
    let mut db = SynraDb::open_in_memory()?;
    db.migrate()?;
    let trail = Trail::new(&db, Journal::new());
    for index in 0..2 * BATCH + 1 {
        trail.input.try_send(AuditRecord {
            plugin_id: "@example/test".into(),
            capability: "device:list".into(),
            outcome: "allowed".into(),
            at_ms: 123,
            elapsed_ms: None,
            trace_id: Some(index.to_string()),
        })?;
    }
    trail.write(&db, trail.pending.try_recv()?);
    assert_eq!(db.audit_count()?, BATCH);
    assert_eq!(trail.pending.len(), BATCH + 1);
    trail.flush(&db);
    assert!(trail.pending.is_empty());
    let rows = db.audit_trail()?;
    assert_eq!(rows.len(), 2 * BATCH + 1);
    for (index, entry) in rows.iter().rev().enumerate() {
        assert_eq!(entry.trace_id, Some(index.to_string()));
    }
    assert!(!trail.status.incomplete.load(Ordering::Relaxed));
    Ok(())
}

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
