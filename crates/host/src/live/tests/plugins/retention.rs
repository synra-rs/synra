use super::*;
use synra_store::{DB_FILE_NAME, SynraDb, records::AuditRecord, sqlite::now_ms};

#[test]
fn retention_is_profile_local_and_only_a_current_valid_save_removes_history() -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = profile(&root, "audit-settings");
    let host = Host::start(config.clone())?;
    let db = SynraDb::open(&config.directory.join(DB_FILE_NAME))?;
    let defaults = wait(&host, |s| s.plugins.ready).plugins.audit_days;
    assert_eq!(defaults, Some(14));
    let save = |baseline, days| host.manage_plugin(AuditRetention { baseline, days });
    save(defaults, 30)?;
    wait(&host, |s| s.plugins.audit_days == Some(30));
    let mut row = AuditRecord {
        plugin_id: ID.into(),
        capability: "device:list".into(),
        outcome: "allowed".into(),
        at_ms: now_ms(),
        elapsed_ms: None,
        trace_id: None,
    };
    db.record_audit(&row)?;
    row.at_ms -= 20 * 86_400_000;
    db.record_audit(&row)?;
    assert!(save(Some(14), 1).is_err());
    assert!(save(Some(30), 0).is_err());
    assert!(save(Some(30), 3651).is_err());
    assert_eq!(db.audit_count()?, 2);
    host.shutdown(LIMIT)?;
    let host = Host::start(config.clone())?;
    wait(&host, |s| s.plugins.audit_days == Some(30));
    assert_eq!(db.audit_count()?, 2);
    host.manage_plugin(AuditRetention {
        baseline: Some(30),
        days: 1,
    })?;
    assert_eq!(db.audit_count()?, 1);
    host.shutdown(LIMIT)?;

    // An invalid preference must not silently delete old audit history.
    db.record_audit(&row)?;
    db.set_config(
        "audit.retentionDays",
        &serde_json::json!("invalid"),
        now_ms(),
    )?;
    let host = Host::start(config)?;
    assert!(
        wait(&host, |s| s.plugins.ready)
            .plugins
            .audit_days
            .is_none()
    );
    assert_eq!(db.audit_count()?, 2);
    host.manage_plugin(AuditRetention {
        baseline: None,
        days: 3650,
    })?;
    assert_eq!(db.audit_count()?, 2);
    let other = Host::start(profile(&root, "other-audit-settings"))?;
    assert_eq!(
        wait(&other, |s| s.plugins.ready).plugins.audit_days,
        defaults
    );
    Ok(())
}
