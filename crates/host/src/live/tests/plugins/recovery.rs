use super::*;
use crate::diagnostics::Event;

#[test]
fn a_plugin_with_a_retired_action_can_be_removed_and_reinstalled() -> Result<()> {
    use synra_store::{DB_FILE_NAME, SynraDb, sqlite::PluginVersionRecord};

    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "retired-action");
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let host = Host::start(config.clone())?;
    let first = install(&host, &package)?;
    host.shutdown(LIMIT)?;

    // Simulate upgrading the app with the previous manifest on disk and in SQLite.
    let path = first.directory.join("manifest.json");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
    old["contributes"] = serde_json::json!({"plugin.actions": [{
        "id": "inbox", "title": "Files", "icon": "inbox",
        "platforms": ["mobile"], "command": "host.openInbox"
    }]});
    let text = old.to_string();
    fs::write(&path, &text)?;
    let db = SynraDb::open(&config.directory.join(DB_FILE_NAME))?;
    let active = db.active_plugin(ID)?.unwrap();
    db.record_plugin_version(&PluginVersionRecord {
        plugin_id: ID,
        version: &active.version,
        artifact: &active.artifact,
        digest: &active.digest,
        manifest: &text,
        ..Default::default()
    })?;
    drop(db);

    let host = Host::start(config.clone())?;
    let failed = card(&host, |_| true);
    assert!(failed.failure.as_deref().unwrap().contains("inbox"));
    assert!(!failed.enabled && !failed.active);
    host.manage_plugin(Remove(failed.key))?;
    wait(&host, |s| s.plugins.installed.is_empty());
    assert!(!first.directory.exists());
    host.shutdown(LIMIT)?;

    let restarted = Host::start(config)?;
    assert!(
        wait(&restarted, |s| s.plugins.ready)
            .plugins
            .installed
            .is_empty()
    );
    let fresh = install(&restarted, &package)?;
    assert!(fresh.failure.is_none() && !fresh.approved && !fresh.enabled);
    restarted.shutdown(LIMIT)?;
    Ok(())
}

#[test]
fn interrupted_uninstall_restores_the_disabled_package_and_allows_retry() -> Result<()> {
    use crate::{Language, Locale};
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "interrupted-removal");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let first = install(&host, &package)?;
    host.manage_plugin(Consent(first.key, vec![]))?;
    let approved = card(&host, |p| p.approved);
    host.shutdown(LIMIT)?;

    let pending = config.directory.join(".install-staging/removing-acme+note");
    fs::rename(&approved.directory, &pending)?;
    let host = Host::start(config)?;
    let restored = card(&host, |_| true);
    assert_eq!(restored.key, approved.key);
    assert!(restored.approved && !restored.enabled && !restored.active);
    assert!(restored.directory.join("plugin.wasm").is_file());
    assert!(!pending.exists());

    fs::write(&pending, b"occupied")?;
    for (language, prefix) in [
        (Language::English, "Uninstall failed"),
        (Language::Chinese, "卸载失败"),
    ] {
        host.set_locale(Locale::Fixed(language))?;
        let error = host
            .manage_plugin(Remove(restored.key.clone()))
            .unwrap_err();
        assert!(error.to_string().starts_with(prefix), "{error:#}");
        assert_eq!(fs::read(&pending)?, b"occupied");
    }
    fs::remove_file(&pending)?;
    host.manage_plugin(Remove(restored.key))?;
    wait(&host, |s| s.plugins.installed.is_empty());
    assert!(!restored.directory.exists() && !pending.exists());
    Ok(())
}

#[test]
fn restarting_after_an_unrecorded_install_allows_a_clean_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "interrupted-install");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    install(&host, &package)?;
    host.shutdown(LIMIT)?;

    // Recreate the on-disk boundary just before the first DB transaction.
    let target = config.directory.join("plugins/acme+note");
    let marker = config
        .directory
        .join(".install-staging/install-acme+note.json");
    fs::copy(target.join("manifest.json"), &marker)?;
    let mut db = synra_store::SynraDb::open(&config.directory.join(synra_store::DB_FILE_NAME))?;
    assert!(db.remove_plugin(ID)?);
    drop(db);
    let restarted = Host::start(config)?;
    let ready = wait(&restarted, |s| s.plugins.ready);
    assert!(ready.plugins.installed.is_empty());
    assert!(ready.plugins.review.is_none());
    assert!(!marker.exists() && !target.exists());
    let fresh = install(&restarted, &package)?;
    assert!(!fresh.approved && !fresh.active && !fresh.enabled);
    restarted.shutdown(LIMIT)?;
    Ok(())
}

#[test]
fn restarting_after_the_first_rename_recovers_the_authorized_version() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "interrupted-upgrade");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let fresh = install(&host, &package)?;
    host.manage_plugin(Consent(fresh.key, vec![]))?;
    host.manage_plugin(Enable(card(&host, |p| p.approved).key))?;
    let original = card(&host, |p| p.active);
    host.shutdown(LIMIT)?;

    let installed = config.directory.join("plugins/acme+note");
    let backup = config
        .directory
        .join(".install-staging/previous-@acme_note");
    fs::rename(&installed, &backup)?;
    let restarted = Host::start(config)?;
    let restored = card(&restarted, |p| p.active);
    assert!(restored.approved && restored.failure.is_none());
    assert_eq!(restored.key, original.key);
    assert_eq!(restored.version, "1.0.0");
    assert!(installed.join("manifest.json").is_file());
    assert!(!backup.exists());
    restarted.shutdown(LIMIT)?;
    Ok(())
}

fn interrupt(config: &HostConfig) -> Result<()> {
    for _ in 0..synra_observe::crash::SAFE_MODE_THRESHOLD {
        let mut owner = Profile::claim(config.clone())?.unwrap();
        let status = owner.begin_desktop();
        assert_eq!(owner.begin_desktop(), status);
        assert!(!status.plugins_paused());
    }
    Ok(())
}

#[test]
fn recovery_preserves_consent_and_requires_restart_to_run_guests() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "recovery");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let fresh = install(&host, &package)?;
    host.manage_plugin(Consent(fresh.key, vec![]))?;
    host.manage_plugin(Enable(card(&host, |p| p.approved).key))?;
    let running = card(&host, |p| p.active);
    host.shutdown(LIMIT)?;

    interrupt(&config)?;
    let mut owner = Profile::claim(config.clone())?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    assert!(owner.finish_desktop().is_err());
    safe.scan()?;
    assert!(
        safe.diagnostics()
            .after(0)
            .iter()
            .any(|entry| entry.event == Event::SafeMode)
    );
    let paused = card(&safe, |_| true);
    assert_eq!(running.key, paused.key);
    assert!(paused.enabled && paused.approved && !paused.active && paused.failure.is_none());
    assert!(safe.manage_plugin(Reload(paused.key)).is_err());
    assert!(safe.manage_plugin(Review(package.clone())).is_err());
    assert!(safe.snapshot().plugins.review.is_none());
    assert_eq!(owner.acknowledge_exit()?, Recovery::ResumeOnRestart);
    assert!(safe.manage_plugin(Review(package)).is_err());
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    assert_eq!(owner.begin_desktop(), Recovery::Clean);
    let resumed = owner.start()?;
    assert_eq!(card(&resumed, |p| p.active).key, running.key);
    resumed.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    drop(owner);

    interrupt(&config)?;
    let mut owner = Profile::claim(config)?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    let paused = card(&safe, |_| true);
    safe.manage_plugin(Disable(paused.key))?;
    let disabled = card(&safe, |p| !p.enabled);
    assert!(safe.manage_plugin(Enable(disabled.key.clone())).is_err());
    assert!(
        safe.manage_plugin(Consent(disabled.key.clone(), vec![]))
            .is_err()
    );
    safe.manage_plugin(Revoke(disabled.key))?;
    safe.manage_plugin(Remove(card(&safe, |p| !p.approved).key))?;
    wait(&safe, |s| s.plugins.installed.is_empty());
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    Ok(())
}

#[test]
fn publisher_keys_are_visible_but_read_only_during_safe_mode() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "safe-keys");
    let host = Host::start(config.clone())?;
    let package = crate::signed_fixture(dir.path(), ID, &[], false)?;
    let signer = install(&host, &package)?.signer.unwrap();
    host.shutdown(LIMIT)?;
    interrupt(&config)?;
    let mut owner = Profile::claim(config)?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    let snapshot = wait(&safe, |s| s.plugins.ready);
    assert_eq!(&snapshot.plugins.publishers[0], &signer);
    assert!(
        safe.manage_plugin(Publisher(
            snapshot.plugins.publisher_request,
            signer,
            crate::KeyDecision::Trusted
        ))
        .is_err()
    );
    let after = wait(&safe, |s| s.plugins.revision > snapshot.plugins.revision);
    assert_eq!(
        after.plugins.publishers[0].decision,
        crate::KeyDecision::Seen
    );
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    Ok(())
}
