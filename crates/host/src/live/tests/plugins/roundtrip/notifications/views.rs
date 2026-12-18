//! A real event runs on the event worker, outside the page command queue.
use super::*;
use crate::{PageChanges, PluginPage, view::Component};
use smol::block_on;

fn next(changes: &PageChanges) -> bool {
    block_on(smol::future::race(changes.changed(), async {
        smol::Timer::after(LIMIT).await;
        panic!("missing page notification")
    }))
}

fn observe(page: &mut PluginPage) -> Result<bool> {
    let result = block_on(page.observe()?);
    page.apply_change(result)
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_delivered_device_change_refreshes_the_view_and_revoke_ends_the_subscription() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "observer"))?;
    let b = Host::start(profile(&dir, "phone"))?;
    let key = run(&a, install(&a, &watcher(dir.path())?)?, "none")?.key;
    let mut page = block_on(a.open_plugin_page(key.clone()))?;
    let changes = page.take_changes().unwrap();
    assert!(page.take_changes().is_none());
    let old = page.session().unwrap().activation(4).unwrap();
    assert!(page.session().unwrap().activation(6).is_none());
    discover(&a, &b)?;
    let (_, incoming) = prompt(&a, &b)?;
    b.pairing(Accept(incoming))?;
    let peer = b.snapshot().local_id;
    wait(&a, paired(peer));
    assert!(next(&changes));
    assert!(observe(&mut page)?);
    assert!(
        matches!(page.session().unwrap().view().unwrap().component(6),
        Some(Component::SelectFile { target, .. }) if *target == peer)
    );
    assert!(page.activate(&old).is_err());
    let click = page.session().unwrap().activation(4).unwrap();
    a.invoke_plugin(key.clone(), "targets", json!({}))?;
    assert!(next(&changes));
    assert!(!observe(&mut page)?, "unchanged tree must retain controls");
    let late = page.observe()?;
    let gesture = page.activate(&click)?;
    assert!(!page.apply_change(block_on(late))?);
    page.apply(block_on(gesture))?;
    a.manage_plugin(Revoke(key))?;
    assert!(!next(&changes));
    assert!(page.session().is_none());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_background_trap_invalidates_the_lease_even_without_a_view_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "background-trap");
    let db = config.directory.join(DB_FILE_NAME);
    let host = Host::start(config)?;
    let package = watcher_entry(dir.path(), "trap")?;
    let key = run(&host, install(&host, &package)?, "none")?.key;
    let mut page = block_on(host.open_plugin_page(key.clone()))?;
    let changes = page.take_changes().unwrap();
    let click = page.session().unwrap().activation(4).unwrap();
    SynraDb::open(&db)?.pair_device(&devices::peer("android"))?;
    host.running.lock().as_ref().unwrap().state.invalidate();
    assert!(!next(&changes));
    assert!(page.session().is_none());
    assert!(page.refresh().is_err());
    let mut fresh = block_on(host.open_plugin_page(key))?;
    assert!(fresh.activate(&click).is_err());
    // The host must release the profile even with old UI handles still alive.
    host.shutdown(LIMIT)?;
    let restarted = Host::start(profile(&dir, "background-trap"))?;
    restarted.shutdown(LIMIT)?;
    dir.close()?;
    Ok(())
}
