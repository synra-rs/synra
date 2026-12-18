use super::*;

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn favorite_is_local_survives_disable_and_is_forgotten_on_uninstall() -> Result<()> {
    let root = tempfile::tempdir()?;
    let package = prepare_as(root.path(), "@acme/lab-view")?;
    let config = profile(&root, "first");
    let host = Host::start(config.clone())?;
    let installed = install(&host, &package)?;
    assert!(installed.has_view && !installed.favorite);
    let key = installed.key.clone();
    host.manage_plugin(Favorite(key.clone(), true))?;
    let pinned = card(&host, |p| p.favorite);
    assert_eq!(pinned.key, key);
    assert!(!pinned.approved && !pinned.enabled && !pinned.active);

    let active = run(&host, pinned, "none")?;
    assert!(active.favorite);
    assert!(host.manage_plugin(Favorite(key, false)).is_err());
    host.manage_plugin(Disable(active.key))?;
    let disabled = card(&host, |p| !p.enabled);
    assert!(disabled.favorite && !disabled.active);
    host.shutdown(LIMIT)?;

    let host = Host::start(config)?;
    let restored = card(&host, |_| true);
    assert!(restored.favorite && !restored.enabled);
    let second = Host::start(profile(&root, "second"))?;
    assert!(!install(&second, &package)?.favorite);
    host.manage_plugin(Favorite(restored.key.clone(), false))?;
    card(&host, |p| !p.favorite);
    host.manage_plugin(Favorite(restored.key.clone(), true))?;
    card(&host, |p| p.favorite);
    host.manage_plugin(Remove(restored.key.clone()))?;
    wait(&host, |s| s.plugins.installed.is_empty());
    let fresh = install(&host, &package)?;
    assert!(!fresh.favorite && !fresh.approved);
    assert!(host.manage_plugin(Favorite(restored.key, true)).is_err());
    Ok(())
}
