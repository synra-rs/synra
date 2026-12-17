//! Real page gestures, async status delivery and independent receiver consent.
use super::*;
use crate::PluginPage;
use smol::block_on;

fn click(page: &mut PluginPage, node: u32) -> Result<Option<PluginSyncPlan>> {
    let event = page.session().unwrap().activation(node).unwrap();
    let update = block_on(page.activate(&event)?);
    page.apply(update)
}

fn refresh(page: &mut PluginPage) -> Result<()> {
    let update = block_on(page.refresh()?);
    assert!(page.apply(update)?.is_none());
    Ok(())
}

fn probe(a: &Host, page: &mut PluginPage) -> Result<()> {
    let delivered = a.plugin_events()?.1.delivered;
    assert!(click(page, 7)?.is_none());
    until(a, |_, events| events.delivered > delivered);
    refresh(page)
}

fn request(a: &Host, page: &mut PluginPage) -> Result<PluginSyncPlan> {
    probe(a, page)?;
    Ok(click(page, 9)?.expect("missing peer offers a host review"))
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn guest_can_prompt_but_only_the_two_users_can_send_and_receive() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let plugin = run(&a, install(&a, &prepare(dir.path())?)?, "none")?;
    let mut page = block_on(a.open_plugin_page(plugin.key.clone()))?;
    assert!(page.session().unwrap().activation(9).is_none());
    let plan = request(&a, &mut page)?;
    assert_eq!(plan.key(), &plugin.key);
    assert_eq!(plan.version(), plugin.version);
    assert_eq!(plan.target(), b.snapshot().local_id);
    drop(plan);
    assert!(b.snapshot().transfers.is_empty());
    let plan = request(&a, &mut page)?;
    assert!(b.snapshot().transfers.is_empty());
    transfer(plan, &b, true)?;
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn action_receipts_and_pre_suspend_probes_cannot_prompt_from_a_view() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = run(&a, install(&a, &prepare(dir.path())?)?, "none")?.key;
    let mut page = block_on(a.open_plugin_page(key.clone()))?;
    missing(&a, &key, &b)?;
    refresh(&mut page)?;
    assert!(click(&mut page, 9).is_err());
    refresh(&mut page)?;
    probe(&a, &mut page)?;
    page.suspend();
    refresh(&mut page)?;
    assert!(click(&mut page, 9).is_err());
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn review_cannot_outlive_the_exact_publication_that_requested_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = run(&a, install(&a, &prepare(dir.path())?)?, "none")?.key;
    let mut page = block_on(a.open_plugin_page(key))?;
    let plan = request(&a, &mut page)?;
    refresh(&mut page)?;
    assert!(plan.confirm().is_err());
    let plan = request(&a, &mut page)?;
    page.suspend();
    refresh(&mut page)?;
    assert!(plan.confirm().is_err());
    let plan = request(&a, &mut page)?;
    drop(page);
    assert!(plan.confirm().is_err());
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}
