use super::*;

#[test]
fn accept_once_enables_exactly_the_reviewed_package_and_survives_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "fast");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &["device:list"])?;
    let discarded = review(&host, &package)?;
    host.manage_plugin(Discard(discarded))?;
    wait(&host, |s| s.plugins.review.is_none());
    let current = review(&host, &package)?;
    assert!(host.manage_plugin(InstallAndEnable(discarded)).is_err());
    assert!(host.snapshot().plugins.installed.is_empty());
    host.manage_plugin(InstallAndEnable(current))?;
    assert!(host.manage_plugin(InstallAndEnable(current)).is_err());
    let installed = card(&host, |p| p.active);
    assert!(installed.approved && installed.enabled && installed.capabilities[0].granted);
    host.shutdown(LIMIT)?;
    drop(host);
    let host = Host::start(config)?;
    let active = card(&host, |p| p.active);
    assert_eq!(active.version, installed.version);
    host.manage_plugin(Revoke(active.key))?;
    let stopped = card(&host, |p| !p.enabled);
    assert!(!stopped.active && !stopped.approved && !stopped.capabilities[0].granted);
    Ok(())
}

#[test]
fn failed_start_after_overwrite_can_retry_without_reinstalling() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "retry");
    let host = Host::start(config.clone())?;
    for version in ["1.0.0", "2.0.0"] {
        let package = plugin_fixture(dir.path(), ID, version, &[])?;
        let token = review(&host, &package)?;
        if version == "1.0.0" {
            host.manage_plugin(InstallAndEnable(token))?;
            card(&host, |p| p.active);
            continue;
        }
        let list = config.directory.join("revocations.json");
        fs::write(&list, "invalid")?;
        let error = host.manage_plugin(InstallAndEnable(token)).unwrap_err();
        assert_eq!(
            error.downcast_ref::<crate::InstalledInactive>(),
            Some(&crate::InstalledInactive::Activation)
        );
        let failed = card(&host, |p| p.version == version && p.failure.is_some());
        assert!(failed.approved && !failed.enabled && !failed.active);
        assert!(host.manage_plugin(InstallAndEnable(token)).is_err());
        fs::remove_file(list)?;
        host.manage_plugin(Enable(failed.key))?;
        assert_eq!(card(&host, |p| p.active).version, version);
    }
    Ok(())
}

#[test]
fn changing_authority_expires_an_open_local_review_but_allows_discard() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "stale"))?;
    let path = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let first = review(&host, &path)?;
    host.manage_plugin(InstallAndEnable(first))?;
    let original = card(&host, |p| p.active);
    let token = review(&host, &path)?;
    assert!(host.snapshot().plugins.review_is_current(token));
    host.manage_plugin(Disable(original.key))?;
    let next = wait(&host, |s| !s.plugins.review_is_current(token));
    assert_eq!(next.plugins.review.as_ref().unwrap().request, token);
    assert!(host.manage_plugin(InstallAndEnable(token)).is_err());
    host.manage_plugin(Discard(token))?;
    wait(&host, |s| s.plugins.review.is_none());
    Ok(())
}

#[test]
fn same_version_overwrite_requires_confirmation_and_rebinds_permissions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "overwrite");
    let host = Host::start(config.clone())?;
    let original = plugin_fixture(dir.path(), ID, "1.0.0", &["device:list"])?;
    let first = review(&host, &original)?;
    host.manage_plugin(InstallAndEnable(first))?;
    let old = card(&host, |p| p.active);
    let changed = plugin_fixture(dir.path(), ID, "1.0.0", &["storage:local:read"])?;
    let cancelled = review(&host, &changed)?;
    let snapshot = host.snapshot();
    let prompt = snapshot.plugins.review.as_ref().unwrap();
    assert_eq!(prompt.previous.as_deref(), Some("1.0.0"));
    assert_eq!(prompt.capabilities[0].name, "storage:local:read");
    host.manage_plugin(Discard(cancelled))?;
    wait(&host, |s| s.plugins.review.is_none());
    assert_eq!(card(&host, |p| p.active).key, old.key);

    let blocked = review(&host, &changed)?;
    let backup = config
        .directory
        .join(".install-staging")
        .join(format!("previous-{}", ID.replace('/', "_")));
    fs::create_dir_all(&backup)?;
    assert!(host.manage_plugin(InstallAndEnable(blocked)).is_err());
    fs::remove_dir(&backup)?;
    wait(&host, |s| s.plugins.review.is_none());
    assert_eq!(card(&host, |p| p.active).key, old.key);

    let approved = review(&host, &changed)?;
    host.manage_plugin(InstallAndEnable(approved))?;
    let new = card(&host, |p| p.active && p.key != old.key);
    assert_eq!(new.version, old.version);
    assert!(new.approved && new.enabled);
    assert_eq!(new.capabilities.len(), 1);
    assert_eq!(new.capabilities[0].name, "storage:local:read");
    assert!(new.capabilities[0].granted);
    assert!(host.manage_plugin(Disable(old.key)).is_err());
    assert!(host.manage_plugin(InstallAndEnable(approved)).is_err());
    assert_eq!(host.snapshot().plugins.installed.len(), 1);
    host.shutdown(LIMIT)?;
    drop(host);
    let host = Host::start(config)?;
    let restored = card(&host, |p| p.active);
    assert_eq!(restored.capabilities[0].name, "storage:local:read");
    Ok(())
}
