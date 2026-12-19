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
