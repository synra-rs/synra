use super::*;
use synra_store::{SynraDb, records::AuditRecord, sqlite::now_ms};

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn audit_survives_restart_without_payloads_and_clears_only_the_current_plugin() -> Result<()> {
    let root = tempfile::tempdir()?;
    let package = prepare(root.path())?;
    let config = profile(&root, "audit");
    let db_path = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config.clone())?;
    let installed = install(&host, &package)?;
    let stale = installed.key.clone();
    assert!(host.plugin_activity(stale.clone(), 0)?.quota.is_none());
    let guest = run(&host, installed, "none")?;
    for _ in 0..16 {
        host.invoke_plugin(
            guest.key.clone(),
            "targets",
            json!({"secret":"never-persist"}),
        )?;
    }
    let activity = host.plugin_activity(guest.key.clone(), 0)?;
    assert!(activity.quota.unwrap().quota.host_calls_per_sec > 0);
    assert_eq!(activity.rows.len(), 12);
    assert!(activity.more && !activity.incomplete);
    assert!(activity.rows.iter().any(|row| {
        row.capability == "device:list" && row.outcome == Some(crate::AuditOutcome::Allowed)
    }));
    let older = host.plugin_activity(guest.key.clone(), 1)?;
    let continued = host.plugin_activity_after(activity.next.expect("next page"))?;
    assert_eq!(continued.page, 1);
    assert_eq!(continued.rows.len(), older.rows.len());
    assert_eq!(continued.rows[0].at, older.rows[0].at);
    assert!(older.rows[0].at <= activity.rows.last().unwrap().at);
    assert!(host.plugin_activity(guest.key.clone(), u32::MAX).is_err());
    assert!(host.clear_plugin_activity(stale).is_err());
    host.manage_plugin(Disable(guest.key.clone()))?;
    let disabled = card(&host, |p| !p.enabled);
    assert!(host.clear_plugin_activity(guest.key).is_err());
    host.shutdown(LIMIT)?;

    let db = SynraDb::open(&db_path)?;
    let rows = db.audit_trail()?;
    assert!(rows.len() >= 16);
    assert!(!format!("{rows:?}").contains("never-persist"));
    let mut other = AuditRecord {
        plugin_id: "@acme/other".into(),
        capability: "device:list".into(),
        outcome: "denied".into(),
        at_ms: now_ms(),
        elapsed_ms: None,
        trace_id: None,
    };
    db.record_audit(&other)?;
    other.at_ms -= 15 * 86_400_000;
    db.record_audit(&other)?;
    drop(db);

    let host = Host::start(config)?;
    let restored = card(&host, |_| true);
    assert_eq!(restored.key, disabled.key);
    let before = host.plugin_activity(restored.key.clone(), 0)?;
    assert_eq!(before.rows.len(), 12);
    assert!(before.quota.is_none());
    let cleared = host.clear_plugin_activity(restored.key)?;
    assert!(cleared.rows.is_empty() && !cleared.more);
    host.shutdown(LIMIT)?;
    let rows = SynraDb::open(&db_path)?.audit_trail()?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].plugin_id, "@acme/other");
    assert!(rows[0].at_ms > other.at_ms);
    Ok(())
}
