use std::fs;
mod admission;
mod publishers;
mod quick_install;
mod recovery;
mod retention;
mod roundtrip;
#[cfg(feature = "registry")]
mod updates;
use std::path::Path;

use super::*;
use crate::{PluginAction::*, PluginCard, RequestId, plugin_fixture};

const ID: &str = "@acme/note";

fn review(host: &Host, path: &Path) -> Result<RequestId> {
    host.manage_plugin(Review(path.to_owned()))?;
    let snapshot = wait(host, |s| s.plugins.review.is_some());
    Ok(snapshot.plugins.review.as_ref().unwrap().request)
}

pub(super) fn card(host: &Host, predicate: impl Fn(&PluginCard) -> bool) -> PluginCard {
    let snapshot = wait(host, |s| s.plugins.installed.iter().any(&predicate));
    snapshot
        .plugins
        .installed
        .iter()
        .find(|p| predicate(p))
        .unwrap()
        .clone()
}

pub(super) fn install(host: &Host, path: &Path) -> Result<PluginCard> {
    let token = review(host, path)?;
    host.manage_plugin(Install(token))?;
    let snapshot = wait(host, |s| {
        s.plugins.review.is_none()
            && s.plugins
                .installed
                .iter()
                .any(|p| p.source.as_deref() == path.to_str())
    });
    Ok(snapshot
        .plugins
        .installed
        .iter()
        .find(|p| p.source.as_deref() == path.to_str())
        .unwrap()
        .clone())
}

#[test]
fn zero_capability_component_needs_consent_and_enable_even_after_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "zero");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let cancelled = review(&host, &package)?;
    host.manage_plugin(Discard(cancelled))?;
    wait(&host, |s| s.plugins.review.is_none());
    let token = review(&host, &package)?;
    assert!(host.manage_plugin(Install(cancelled)).is_err());
    assert!(host.snapshot().plugins.installed.is_empty());
    fs::remove_file(&package)?;
    host.manage_plugin(Install(token))?;
    assert!(host.manage_plugin(Install(token)).is_err());
    let fresh = card(&host, |_| true);
    assert!(!fresh.approved && !fresh.enabled && !fresh.active);
    assert!(!fresh.has_view && !fresh.favorite);
    assert!(
        host.manage_plugin(Favorite(fresh.key.clone(), true))
            .is_err()
    );
    assert!(host.manage_plugin(Enable(fresh.key.clone())).is_err());
    host.manage_plugin(Consent(fresh.key.clone(), vec![]))?;
    let allowed = card(&host, |p| p.approved);
    assert!(!allowed.enabled && !allowed.active);
    assert!(host.manage_plugin(Enable(fresh.key)).is_err());
    host.manage_plugin(Enable(allowed.key))?;
    let running = card(&host, |p| p.active);
    assert!(running.enabled);
    assert!(host.manage_plugin(Remove(running.key.clone())).is_err());
    host.shutdown(LIMIT)?;
    let host = Host::start(config)?;
    let active = card(&host, |p| p.active);
    host.manage_plugin(Revoke(active.key))?;
    let revoked = card(&host, |p| !p.approved);
    assert!(!revoked.active && !revoked.enabled);
    assert!(host.manage_plugin(Enable(revoked.key.clone())).is_err());
    host.manage_plugin(Remove(revoked.key))?;
    wait(&host, |s| s.plugins.installed.is_empty());
    assert!(!running.directory.exists());
    Ok(())
}

#[test]
fn capability_decisions_are_scoped_and_an_update_needs_new_consent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "update"))?;
    let capabilities = ["storage:local:read", "storage:local:write"];
    let v1 = plugin_fixture(dir.path(), ID, "1.0.0", &capabilities)?;
    let fresh = install(&host, &v1)?;
    assert!(
        host.manage_plugin(Consent(fresh.key.clone(), vec!["device:list".into()]))
            .is_err()
    );
    host.manage_plugin(Consent(fresh.key, vec![capabilities[0].into()]))?;
    let allowed = card(&host, |p| p.approved);
    assert!(allowed.capabilities[0].granted && !allowed.capabilities[1].granted);
    host.manage_plugin(Enable(allowed.key))?;
    let running = card(&host, |p| p.active);
    let next = plugin_fixture(dir.path(), ID, "2.0.0", &capabilities)?;
    let pending = review(&host, &next)?;
    assert_eq!(card(&host, |p| p.active).key, running.key);
    host.manage_plugin(Discard(pending))?;
    wait(&host, |s| s.plugins.review.is_none());
    host.manage_plugin(Disable(running.key))?;
    let old = card(&host, |p| !p.enabled);
    let upgraded = install(&host, &next)?;
    assert_eq!(upgraded.version, "2.0.0");
    assert!(!upgraded.active && !upgraded.enabled && !upgraded.approved);
    assert!(upgraded.capabilities.iter().all(|c| !c.granted));
    assert!(host.manage_plugin(Consent(old.key, vec![])).is_err());
    let restore = review(&host, &v1)?;
    assert_eq!(
        host.snapshot()
            .plugins
            .review
            .as_ref()
            .unwrap()
            .previous
            .as_deref(),
        Some("2.0.0")
    );
    host.manage_plugin(Discard(restore))?;
    assert_eq!(card(&host, |p| p.version == "2.0.0").key, upgraded.key);
    Ok(())
}

#[test]
fn real_guest_can_write_only_after_approval_and_its_data_is_removed_on_uninstall() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "guest-storage");
    let host = Host::start(config.clone())?;
    let db = SynraDb::open(&config.directory.join(synra_store::DB_FILE_NAME))?;
    let package = crate::storage_fixture(dir.path(), ID)?;
    let installed = install(&host, &package)?;
    // No granted capabilities, even though execution itself was approved.
    host.manage_plugin(Consent(installed.key, vec![]))?;
    let denied = card(&host, |p| p.approved);
    assert!(host.manage_plugin(Enable(denied.key)).is_err());
    assert!(db.storage_get(ID, "activation")?.is_none());
    let rejected = card(&host, |p| p.failure.is_some());
    host.manage_plugin(Consent(rejected.key, vec!["storage:local:write".into()]))?;
    let ready = card(&host, |p| p.capabilities[0].granted);
    assert!(db.storage_get(ID, "activation")?.is_none());
    host.set_locale(Locale::Fixed(Language::English))?;
    host.manage_plugin(Enable(ready.key))?;
    let active = card(&host, |p| p.active);
    let value = db
        .storage_get(ID, "activation")?
        .expect("guest did not persist activation");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&value)?["locale"],
        "en"
    );
    assert!(db.storage_get("@acme/other", "activation")?.is_none());
    host.manage_plugin(Disable(active.key))?;
    let stopped = card(&host, |p| !p.active);
    host.manage_plugin(Remove(stopped.key))?;
    assert!(db.storage_get(ID, "activation")?.is_none());
    Ok(())
}

#[test]
fn altered_guest_cannot_start_or_break_an_independent_plugin() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "integrity"))?;
    let first = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let other = plugin_fixture(dir.path(), "@acme/other", "1.0.0", &[])?;
    let guest = install(&host, &first)?;
    host.manage_plugin(Consent(guest.key, vec![]))?;
    let allowed = card(&host, |p| p.approved);
    fs::write(
        allowed.directory.join("plugin.wasm"),
        b"not the approved component",
    )?;
    let error = host.manage_plugin(Enable(allowed.key)).unwrap_err();
    assert!(error.to_string().contains("digest"));
    let failed = card(&host, |p| p.failure.is_some());
    assert!(!failed.enabled && !failed.active);
    let second = install(&host, &other)?;
    host.manage_plugin(Consent(second.key, vec![]))?;
    let allowed = card(&host, |p| p.approved && p.key.id.as_str() != ID);
    host.manage_plugin(Enable(allowed.key))?;
    let running = card(&host, |p| p.active);
    assert_eq!(running.key.id.as_str(), "@acme/other");
    Ok(())
}
