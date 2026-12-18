//! Run scripts/roundtrip.ps1 to encode the SDK guest with the matching Core CLI.
mod audit;
mod devices;
mod favorites;
mod files;
mod incoming;
mod latency;
mod notifications;
mod protocol;
mod scope;
mod status;
mod views;

use serde_json::{Value, json};
use std::time::Instant;
use synra_store::DB_FILE_NAME;

use super::*;

const ORIGINAL: &str = "@acme/roundtrip";
const MANIFEST: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/roundtrip/manifest.json"
));

fn prepare(root: &Path) -> Result<std::path::PathBuf> {
    prepare_as(root, ORIGINAL)
}

fn prepare_as(root: &Path, id: &str) -> Result<std::path::PathBuf> {
    package_guest(root, &MANIFEST.replace(ORIGINAL, id))
}

fn package_guest(root: &Path, manifest: &str) -> Result<std::path::PathBuf> {
    let component = std::env::var_os("SYNRA_ROUNDTRIP_WASM")
        .ok_or_else(|| anyhow::anyhow!("run scripts/roundtrip.ps1 to build the SDK component"))?;
    let source = tempfile::tempdir_in(root)?;
    fs::write(source.path().join("manifest.json"), manifest)?;
    fs::copy(component, source.path().join("plugin.wasm"))?;
    let package = root.join("roundtrip.synra");
    synra_core::install::package_directory(source.path(), &package)
        .map_err(|e| anyhow::anyhow!("{}", e.reason))?;
    Ok(package)
}

fn approve(host: &Host, installed: PluginCard, except: &str) -> Result<PluginCard> {
    let grants = installed
        .capabilities
        .into_iter()
        .map(|c| c.name)
        .filter(|name| !name.starts_with(except))
        .collect();
    let previous = installed.key.revision;
    let id = installed.key.id.clone();
    host.manage_plugin(Consent(installed.key, grants))?;
    Ok(card(host, |p| {
        p.key.id == id && p.approved && p.key.revision != previous
    }))
}

fn run(host: &Host, installed: PluginCard, except: &str) -> Result<PluginCard> {
    let ready = approve(host, installed, except)?;
    let key = ready.key.id.clone();
    host.manage_plugin(Enable(ready.key))?;
    Ok(card(host, |p| p.key.id == key && p.active))
}

fn until(
    host: &Host,
    predicate: impl Fn(&crate::SendReport, &synra_core::plugin_events::EventReport) -> bool,
) {
    let deadline = Instant::now() + LIMIT;
    loop {
        let (sent, events) = host.plugin_events().unwrap();
        if predicate(&sent, &events) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out {sent:?} {events:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn two_real_guests_reply_with_a_correlated_business_result() -> Result<()> {
    roundtrip(ORIGINAL)?;
    // Only the manifest and action argument change. Neither the component
    // nor the host can contain this plugin or its qualified event names.
    let nonce = RequestId::new().to_string();
    roundtrip(&format!("@external/plugin-{}", &nonce[nonce.len() - 12..]))
}

fn roundtrip(owner: &str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare_as(dir.path(), owner)?;
    let (a, b) = hosts(&dir)?;
    let first = run(&a, install(&a, &package)?, "none")?;
    let second = run(&b, install(&b, &package)?, "none")?;
    discover(&a, &b)?;
    let target = b.snapshot().local_id;
    assert_eq!(first.key.id.as_str(), owner);
    let targets = a.invoke_plugin(first.key.clone(), "targets", json!({}))?;
    assert_eq!(
        targets,
        json!({
            (target.to_string()): {
                "name": b.snapshot().local_name, "kind":"desktop", "platform":"desktop", "online":true
            }
        })
    );
    let args = json!({"target": target,"token":"alpha","owner":owner});
    for action in ["nonexistent", "invalid", "foreign", "undeclared"] {
        assert!(
            a.invoke_plugin(first.key.clone(), action, args.clone())
                .is_err(),
            "{action}"
        );
    }
    let queued = a.invoke_plugin(first.key.clone(), "probe", args.clone())?;
    assert_eq!(queued, json!({"queued":"alpha"}));
    until(&a, |sent, events| {
        sent.admitted == 1 && events.delivered == 2
    });
    until(&b, |sent, events| {
        sent.admitted == 1 && events.delivered == 1
    });
    let read = |side: &str, key: &str| -> Result<Value> {
        let db = SynraDb::open(&dir.path().join(side).join(DB_FILE_NAME))?;
        let text = db.storage_get(first.key.id.as_str(), key)?.unwrap();
        Ok(serde_json::from_str(&text)?)
    };
    let handled = read("receiver", "handled")?;
    let answer = read("sender", "answer")?;
    let local = read("sender", "completed")?;
    assert_eq!(handled["from"], a.snapshot().local_id.to_string());
    assert_eq!(handled["payload"]["value"], 41);
    assert_eq!(answer["from"], target.to_string());
    assert_eq!(answer["senderPluginId"], owner);
    assert_eq!(handled["event"], format!("_plugin.{owner}.request"));
    assert_eq!(answer["payload"], json!({"token":"alpha", "value":42}));
    assert_eq!(answer["traceId"], handled["traceId"]);
    let sent = a.plugin_events()?.0.recent.pop_back().unwrap();
    assert_eq!(sent.target, target);
    assert_eq!(sent.plugin, first.key.id);
    assert_eq!(sent.admission, Ok(()));
    assert_eq!(handled["requestId"], sent.request.to_string());
    assert_eq!(answer["traceId"], sent.trace.to_string());
    assert_eq!(answer["traceId"], local["traceId"]);
    assert_ne!(answer["requestId"], handled["requestId"]);
    assert_eq!(local["from"], handled["from"]);

    b.manage_plugin(Revoke(second.key.clone()))?;
    let next = json!({"target":target,"token":"after-revocation","owner":owner});
    a.invoke_plugin(first.key.clone(), "probe", next)?;
    until(&b, |_, events| events.unhandled == 1);
    assert_eq!(read("receiver", "handled")?, handled);
    assert_eq!(read("sender", "answer")?, answer);
    b.forget_test_peer(a.snapshot().local_id)?;
    a.invoke_plugin(first.key.clone(), "probe", args.clone())?;
    until(&a, |sent, _| sent.failed == 1);
    assert_eq!(
        a.plugin_events()?.0.recent.back().unwrap().admission,
        Err(synra_protocol::ErrorCode::CapabilityDenied)
    );
    a.manage_plugin(Revoke(first.key.clone()))?;
    assert!(a.invoke_plugin(first.key.clone(), "probe", args).is_err());
    for (host, old) in [(&a, first), (&b, second)] {
        let disabled = card(host, |p| p.key.id == old.key.id && !p.approved && !p.active);
        host.manage_plugin(Remove(disabled.key))?;
        let empty = wait(host, |s| s.plugins.ready && s.plugins.installed.is_empty());
        assert!(empty.plugins.error.is_none());
        assert!(empty.plugins.find_by_id(owner).is_none());
        assert!(
            host.invoke_plugin(old.key.clone(), "targets", json!({}))
                .is_err()
        );
        assert!(smol::block_on(host.open_plugin_page(old.key)).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn sender_and_subscriber_make_independent_permission_decisions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let (a, b) = hosts(&dir)?;
    let no_list = approve(&a, install(&a, &package)?, "device:list")?;
    let refused = a.manage_plugin(Enable(no_list.key)).unwrap_err();
    assert!(refused.to_string().contains("device-list"));
    let failed = card(&a, |p| p.failure.is_some());
    let no_send = approve(&a, failed, "device:send:")?;
    let refused = a.manage_plugin(Enable(no_send.key.clone())).unwrap_err();
    // Both imports require device:send. The loader stops at the first uncovered import.
    let reason = refused.to_string();
    assert!(
        ["device-send", "device-plugin-status"]
            .iter()
            .any(|import| {
                reason.contains(&format!(
                    "synra:plugin/host#{import}, which its capabilities do not cover"
                ))
            }),
        "{reason}"
    );
    let failed = card(&a, |p| {
        p.failure.is_some() && p.key.revision != no_send.key.revision
    });
    assert!(!failed.active && !failed.enabled);
    run(&b, install(&b, &package)?, "event:subscribe:")?;
    let args = json!({"target": b.snapshot().local_id, "token":"beta","owner":ORIGINAL});
    assert!(
        a.invoke_plugin(no_send.key.clone(), "probe", args.clone())
            .is_err()
    );
    assert_eq!(a.plugin_events()?.0.admitted, 0);
    let first = run(&a, failed, "none")?;
    discover(&a, &b)?;
    a.invoke_plugin(first.key.clone(), "probe", args.clone())?;
    until(&a, |sent, _| sent.admitted == 1);
    until(&b, |_, events| events.refused == 1);
    assert_eq!(b.plugin_events()?.1.delivered, 0);
    a.forget_test_peer(b.snapshot().local_id)?;
    assert!(a.invoke_plugin(first.key, "probe", args).is_err());
    Ok(())
}
