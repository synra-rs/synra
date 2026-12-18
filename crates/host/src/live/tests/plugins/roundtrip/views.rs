use super::*;
use crate::{PluginPage, view::Component};
use smol::block_on;

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_guest_trap_closes_the_view_and_invalidates_all_old_controls() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "fault"))?;
    let package = package_guest(dir.path(), &MANIFEST.replace("counter", "trap"))?;
    let key = run(&host, install(&host, &package)?, "none")?.key;
    let mut page = block_on(host.open_plugin_page(key.clone()))?;
    let click = page.session().unwrap().activation(4).unwrap();
    let update = block_on(page.activate(&click)?);
    assert!(page.apply(update).is_err());
    assert!(page.session().is_none());
    assert!(page.refresh().is_err());
    let mut fresh = block_on(host.open_plugin_page(key))?;
    assert!(fresh.activate(&click).is_err());
    check(&fresh, 0);
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn revoking_after_a_queued_click_prevents_publication_and_replay() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "pending-click"))?;
    let first = run(&host, install(&host, &prepare(dir.path())?)?, "none")?;
    let mut page = block_on(host.open_plugin_page(first.key.clone()))?;
    let click = page.session().unwrap().activation(4).unwrap();

    // activate queues the guest interaction synchronously. Hold the response
    // until the same worker has acknowledged revocation, without timing sleeps.
    let pending = page.activate(&click)?;
    host.manage_plugin(Revoke(first.key))?;
    assert!(page.apply(block_on(pending)).is_err());
    assert!(page.session().is_none());
    assert!(page.activate(&click).is_err());

    let active = run(&host, card(&host, |p| !p.approved), "none")?;
    let mut reopened = block_on(host.open_plugin_page(active.key.clone()))?;
    assert!(reopened.activate(&click).is_err());
    drop(page);
    check(&reopened, 0);
    let fresh = reopened.session().unwrap().activation(4).unwrap();
    let update = block_on(reopened.activate(&fresh)?);
    reopened.apply(update)?;
    check(&reopened, 1);
    drop(reopened);
    check(&block_on(host.open_plugin_page(active.key))?, 0);
    Ok(())
}

fn check(page: &PluginPage, n: u32) {
    let view = page.session().unwrap().view().unwrap();
    assert_eq!(view.activation(4), Some("increment"));
    assert_eq!(
        view.component(3),
        Some(&Component::Status(format!("已点击 {n} 次").into()))
    );
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn the_component_owns_state_and_a_click_can_only_target_its_current_frame() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "views"))?;
    let package = prepare(dir.path())?;
    let card = run(&host, install(&host, &package)?, "none")?;
    assert!(card.has_view);
    let open = || block_on(host.open_plugin_page(card.key.clone()));
    let mut page = open()?;
    assert!(open().is_err());
    check(&page, 0);
    let click = page.session().unwrap().activation(4).unwrap();
    let change = page.activate(&click)?;
    assert!(page.activate(&click).is_err());
    page.apply(block_on(change))?;
    check(&page, 1);
    let late = page.refresh()?;
    let latest = page.refresh()?;
    page.apply(block_on(latest))?;
    assert!(page.apply(block_on(late)).is_err());
    check(&page, 1);
    let before_close = page.session().unwrap().activation(4).unwrap();
    let pending = page.refresh()?;
    drop(page);
    let mut next = open()?;
    assert!(next.apply(block_on(pending)).is_err());
    assert!(next.activate(&before_close).is_err());
    check(&next, 0);
    let pending = next.refresh()?;
    host.manage_plugin(Revoke(card.key.clone()))?;
    assert!(next.session().is_none());
    assert!(next.apply(block_on(pending)).is_err());
    assert!(open().is_err());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn revocation_beats_a_same_revision_read_and_cannot_target_the_next_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "same-revision"))?;
    let installed = install(&host, &prepare(dir.path())?)?;
    let active = run(&host, installed, "none")?;
    let mut page = block_on(host.open_plugin_page(active.key.clone()))?;
    let old = page.take_changes().unwrap();
    let click = page.session().unwrap().activation(4).unwrap();
    assert!(old.belongs_to(&page));

    // Both passive reads return the unchanged counter. Hold their results
    // until after the host revokes the guest, without requesting a new frame.
    let late = block_on(page.observe()?);
    let replay = block_on(page.observe()?);
    page.request_refresh();
    host.manage_plugin(Revoke(active.key))?;
    assert!(page.session().is_none());
    assert!(page.apply_change(late).is_err());
    assert!(page.activate(&click).is_err());

    let revoked = card(&host, |p| !p.approved);
    let resumed = run(&host, revoked, "none")?;
    let mut next = block_on(host.open_plugin_page(resumed.key))?;
    assert!(!block_on(old.changed()));
    assert!(!old.belongs_to(&next));
    assert!(!next.apply_change(replay)?);
    assert!(next.activate(&click).is_err());
    check(&next, 0);
    let fresh = next.session().unwrap().activation(4).unwrap();
    let result = block_on(next.activate(&fresh)?);
    next.apply(result)?;
    check(&next, 1);
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn reinstalling_the_same_package_isolates_old_reads_clicks_and_close_notifications() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "reinstall"))?;
    let archive = prepare(dir.path())?;
    let first = run(&host, install(&host, &archive)?, "none")?;
    let mut old = block_on(host.open_plugin_page(first.key.clone()))?;
    let changes = old.take_changes().unwrap();
    let click = old.session().unwrap().activation(4).unwrap();
    let read = old.refresh()?;
    host.manage_plugin(Revoke(first.key))?;
    let revoked = card(&host, |p| !p.approved);
    assert!(old.session().is_none());
    host.manage_plugin(Remove(revoked.key))?;
    wait(&host, |s| s.plugins.installed.is_empty());

    let installed = install(&host, &archive)?;
    assert_eq!(installed.version, first.version);
    assert!(!installed.enabled && !installed.approved);
    let active = run(&host, installed, "none")?;
    let mut fresh = block_on(host.open_plugin_page(active.key))?;
    let current = fresh.session().unwrap().activation(4).unwrap();
    assert!(!changes.belongs_to(&fresh));
    assert!(!block_on(changes.changed()));
    assert!(fresh.apply(block_on(read)).is_err());
    assert!(fresh.activate(&click).is_err());
    drop(old);
    check(&fresh, 0);
    let result = block_on(fresh.activate(&current)?);
    fresh.apply(result)?;
    check(&fresh, 1);
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn reloading_replaces_only_the_selected_session_and_rejects_old_actions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "reload"))?;
    let first = install(&host, &prepare(dir.path())?)?;
    assert!(host.manage_plugin(Reload(first.key.clone())).is_err());
    let approved = approve(&host, first, "none")?;
    assert!(host.manage_plugin(Reload(approved.key.clone())).is_err());
    host.manage_plugin(Enable(approved.key))?;
    let active = card(&host, |p| p.active);
    host.manage_plugin(Favorite(active.key.clone(), true))?;
    let mut old = block_on(host.open_plugin_page(active.key.clone()))?;
    let stale = old.session().unwrap().activation(4).unwrap();
    let pending = old.refresh()?;

    let other_dir = tempfile::tempdir_in(dir.path())?;
    let other = install(&host, &prepare_as(other_dir.path(), "@acme/independent")?)?;
    let other = run(&host, other, "none")?;
    let mut independent = block_on(host.open_plugin_page(other.key))?;
    let click = independent.session().unwrap().activation(4).unwrap();

    host.manage_plugin(Reload(active.key.clone()))?;
    let next = card(&host, |p| p.key.id == active.key.id && p.key != active.key);
    assert!(next.enabled && next.active && next.approved && next.favorite);
    assert_eq!(active.version, next.version);
    assert!(next.capabilities.iter().all(|c| c.granted));
    assert!(old.session().is_none());
    assert!(old.apply(block_on(pending)).is_err());
    assert!(host.manage_plugin(Reload(active.key.clone())).is_err());
    assert!(
        host.invoke_plugin(active.key, "targets", json!({}))
            .is_err()
    );
    let mut fresh = block_on(host.open_plugin_page(next.key))?;
    assert!(fresh.activate(&stale).is_err());
    check(&fresh, 0);
    let result = block_on(independent.activate(&click)?);
    independent.apply(result)?;
    check(&independent, 1);
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn failed_reload_stops_the_old_guest_until_a_verified_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "reload-integrity"))?;
    let active = run(&host, install(&host, &prepare(dir.path())?)?, "none")?;
    let page = block_on(host.open_plugin_page(active.key.clone()))?;
    let path = active.directory.join("plugin.wasm");
    let original = fs::read(&path)?;
    fs::write(&path, "tampered")?;
    let error = host.manage_plugin(Reload(active.key.clone())).unwrap_err();
    assert!(error.to_string().contains("digest"));
    let failed = card(&host, |p| p.failure.is_some());
    assert!(failed.enabled && failed.approved && !failed.active);
    assert_ne!(failed.key, active.key);
    assert!(page.session().is_none());
    assert!(block_on(host.open_plugin_page(failed.key.clone())).is_err());
    fs::write(path, original)?;
    host.manage_plugin(Reload(failed.key.clone()))?;
    let restored = card(&host, |p| p.active && p.key != active.key);
    assert_ne!(restored.key, failed.key);
    assert!(restored.failure.is_none());
    check(&block_on(host.open_plugin_page(restored.key))?, 0);
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn an_undeclared_local_binding_refuses_the_first_frame_and_releases_the_guest() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "bindings"))?;
    let package = package_guest(dir.path(), &MANIFEST.replace("increment", "different"))?;
    let card = run(&host, install(&host, &package)?, "none")?;
    for _ in 0..2 {
        let error = block_on(host.open_plugin_page(card.key.clone()))
            .err()
            .unwrap();
        assert!(error.to_string().contains("页面校验失败"), "{error:#}");
    }
    Ok(())
}
