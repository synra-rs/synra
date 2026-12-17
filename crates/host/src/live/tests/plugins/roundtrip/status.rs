//! A guest sees only its own package's setup state on an explicitly selected peer.
use super::*;
use crate::PluginKey;

mod stale;
mod sync;

fn check(host: &Host, key: &PluginKey, peer: DeviceId, cap: Option<&str>) -> Result<Value> {
    host.invoke_plugin(
        key.clone(),
        "check",
        json!({"target": peer, "capability": cap}),
    )
}

fn begin(host: &Host, key: &PluginKey, peer: DeviceId, cap: Option<&str>) -> Result<RequestId> {
    let response = check(host, key, peer, cap)?;
    Ok(serde_json::from_value(response["request"].clone())
        .unwrap_or_else(|_| panic!("expected a ticket, got {response}")))
}

fn reply(host: &Host, peer: DeviceId, ticket: RequestId, expected: Value) -> Result<()> {
    until(host, |_, events| {
        events
            .recent
            .iter()
            .any(|d| d.request_id == ticket && d.delivered)
    });
    let state = state(host);
    let text = state
        .db
        .lock()
        .storage_get(ORIGINAL, "peer-status")?
        .unwrap();
    let actual: Value = serde_json::from_str(&text)?;
    let report = state.events.report();
    let delivery = report
        .recent
        .iter()
        .find(|d| d.request_id == ticket)
        .unwrap();
    assert_eq!(
        actual,
        json!({
            "event":"_synra.plugin.status.checked", "from":peer, "requestId":ticket,
            "traceId":delivery.trace_id, "payload":expected
        })
    );
    Ok(())
}

fn state(host: &Host) -> Arc<State> {
    host.running.lock().as_ref().unwrap().state.clone()
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn only_an_explicit_absence_allows_sync_and_enabled_does_not_imply_all_grants() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut manifest: Value = serde_json::from_str(MANIFEST)?;
    // Both capabilities are optional for this guest's actual imports.
    manifest["capabilities"].as_array_mut().unwrap().extend([
        json!({"cap":"storage:local:read"}),
        json!({"cap":"log:info"}),
    ]);
    let package = package_guest(dir.path(), &manifest.to_string())?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let key = run(&a, install(&a, &package)?, "log:info")?.key;
    let events = &state(&a).events;
    let status = |cap: Option<&str>, name: &str| -> Result<RequestId> {
        let ticket = begin(&a, &key, peer, cap)?;
        reply(&a, peer, ticket, json!({"status":name}))?;
        assert_eq!(
            events.missing_peer(&key.id, ticket).ok(),
            (name == "missing").then_some(peer)
        );
        Ok(ticket)
    };
    let missing = status(None, "missing")?;
    assert!(events.missing_peer(&key.id, RequestId::new()).is_err());
    let installed = install(&b, &package)?;
    status(None, "awaitingConsent")?;
    assert!(events.missing_peer(&key.id, missing).is_err());
    let approved = approve(&b, installed, "storage:local:read")?;
    status(None, "disabled")?;
    b.manage_plugin(Enable(approved.key))?;
    card(&b, |p| p.active);
    status(Some("storage:local:read"), "permissionRequired")?;
    // Only B holds log:info. A can still ask about B's setup.
    status(Some("log:info"), "enabled")?;
    status(None, "enabled")?;
    assert_eq!(events.report().delivered, 6);
    assert!(b.snapshot().plugins.installed[0].active);
    assert_eq!(b.plugin_events()?.1.delivered, 0);
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn reject_wildcards_undeclared_permissions_unpaired_and_offline_targets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let (a, b) = hosts(&dir)?;
    let key = run(&a, install(&a, &package)?, "none")?.key;
    let target = b.snapshot().local_id;
    for bad in ["device:send:*", "platform:control-pointer", ""] {
        assert_eq!(
            check(&a, &key, target, Some(bad))?,
            json!({"error":"invalid_argument"})
        );
    }
    assert_eq!(
        check(&a, &key, DeviceId::new(), None)?,
        json!({"error":"capability_denied"})
    );
    let state = state(&a);
    state
        .kernel
        .lock()
        .went_offline(target, synra_store::sqlite::now_ms());
    assert_eq!(
        check(&a, &key, target, None)?,
        json!({"error":"device_offline"})
    );
    assert_eq!(state.events.report().delivered, 0);
    Ok(())
}
