use super::peers::{card, catalog, hotkey};
use super::*;

#[test]
fn retention_rejects_invalid_stale_and_cross_session_changes() {
    let root = tempfile::tempdir().unwrap();
    let start = || MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let host = start();
    let epoch = host.snapshot().epoch;
    let initial = catalog(&host, |c| c.ready).audit_days;
    assert_eq!(initial, Some(14));
    for days in [0, 3651, u32::MAX] {
        assert!(
            host.set_audit_retention(epoch.clone(), initial, days)
                .is_err()
        );
    }
    host.set_audit_retention(epoch.clone(), initial, 30)
        .unwrap();
    catalog(&host, |c| c.audit_days == Some(30));
    assert_eq!(
        host.set_audit_retention(epoch.clone(), initial, 1),
        Err(MobileError::Stale)
    );
    host.shutdown().unwrap();
    let other = start();
    assert_eq!(catalog(&other, |c| c.ready).audit_days, Some(30));
    assert_eq!(
        other.set_audit_retention(epoch, Some(30), 1),
        Err(MobileError::Stale)
    );
    assert_eq!(other.library().audit_days, Some(30));
}

#[test]
#[ignore = "requires signed SYNRA_HOTKEY_PACKAGE"]
fn mobile_audit_binds_limits_and_erasure_to_current_installation() {
    let root = tempfile::tempdir().unwrap();
    let host = MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    host.host.emulate_controller(true).unwrap();
    let key = hotkey(&host, false);
    let panel = block_on(host.open_panel(key.clone())).unwrap();
    for _ in 0..14 {
        block_on(panel.refresh()).unwrap();
    }
    let report = host.plugin_audit(key.clone(), 0).unwrap();
    assert!(report.limits.unwrap().memory_bytes > 0);
    assert!(!report.incomplete && report.more);
    assert_eq!(report.items.len(), 12);
    assert!(
        report.items.iter().any(|row| {
            row.capability == "device:list" && row.decision == AuditDecision::Allowed
        })
    );
    let cursor = report.next.unwrap();
    let expected = host.plugin_audit(key.clone(), 1).unwrap();
    // Additional events between reads must not shift the next page.
    block_on(panel.refresh()).unwrap();
    panel.dismiss();
    let next = host.plugin_audit_after(cursor.clone()).unwrap();
    assert_eq!(next.page, 1);
    assert_eq!(next.items.len(), expected.items.len());
    for (item, old) in next.items.iter().zip(expected.items) {
        assert_eq!((item.at_ms, &item.capability), (old.at_ms, &old.capability));
    }
    assert!(next.items[0].at_ms <= report.items.last().unwrap().at_ms);
    assert!(host.plugin_audit(key.clone(), u32::MAX).is_err());
    host.manage(key.clone(), ExtensionAction::Disable).unwrap();
    let current = card(&host, |p| !p.enabled).key;
    assert!(matches!(
        host.plugin_audit_after(cursor),
        Err(MobileError::Stale)
    ));
    assert!(matches!(
        host.clear_plugin_audit(key),
        Err(MobileError::Stale)
    ));
    let mut stale = current.clone();
    stale.epoch.clear();
    assert!(matches!(
        host.clear_plugin_audit(stale),
        Err(MobileError::Stale)
    ));
    let stopped = host.plugin_audit(current.clone(), 0).unwrap();
    assert!(stopped.limits.is_none() && !stopped.items.is_empty());
    let cleared = host.clear_plugin_audit(current).unwrap();
    assert!(cleared.items.is_empty() && !cleared.more);
}
