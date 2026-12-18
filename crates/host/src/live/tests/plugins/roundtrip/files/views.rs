//! The foreground and the guest must agree on the page, control, file and recipient.
use super::*;
use crate::{FileDialog, PluginPage, view::Component};
use smol::block_on;

fn begin(page: &mut PluginPage) -> Result<FileDialog> {
    let event = page.session().unwrap().activation(6).unwrap();
    assert!(page.activate(&event).is_err());
    let request = page.begin_file(&event)?.expect("file button");
    assert!(page.begin_file(&event).is_err());
    request.prepare()
}

fn refresh(page: &mut PluginPage) -> Result<()> {
    let result = block_on(page.refresh()?);
    assert!(page.apply(result)?.is_none());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn only_explicit_confirmation_delivers_a_single_file_and_the_guest_can_read_progress() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let mut page = block_on(a.open_plugin_page(key))?;
    let normal = page.session().unwrap().activation(4).unwrap();
    assert!(page.begin_file(&normal)?.is_none());
    let choice = begin(&mut page)?.choose(&path)?;
    assert!(
        page.observe().is_err(),
        "a passive read must not displace confirmation"
    );
    assert_eq!(choice.file_name(), "给朋友的笔记.txt");
    assert_eq!(choice.size(), fs::metadata(&path)?.len());
    assert_eq!(choice.peer(), b.snapshot().local_id);
    assert!(!choice.device_name().is_empty());
    assert!(b.snapshot().transfers.is_empty());
    let result = block_on(page.confirm_file(choice)?);
    page.apply(result)?;
    let offer = pending(&b);
    assert_eq!(offer.received, 0);
    b.transfer(TransferAction::Accept(offer.id))?;
    wait(&b, |s| s.transfers[0].status == Received);
    state(&a).outbound_workers.lock().join(LIMIT)?;
    assert_eq!(b.snapshot().transfers.len(), 1);
    let saved = b.snapshot().transfers[0].saved_path.clone().unwrap();
    assert_eq!(fs::read(saved)?, fs::read(path)?);
    refresh(&mut page)?;
    assert!(
        matches!(page.session().unwrap().view().unwrap().component(50),
        Some(Component::Status(text)) if text.starts_with("已送达"))
    );
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn refresh_reopen_and_revocation_discard_pending_selections() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let open = || block_on(a.open_plugin_page(key.clone()));
    let mut page = open()?;
    let late = begin(&mut page)?;
    page.suspend();
    assert!(page.session().unwrap().view().is_none());
    assert!(page.observe().is_err());
    refresh(&mut page)?;
    assert!(late.choose(&path).is_err());
    let held = begin(&mut page)?.choose(&path)?;
    page.suspend();
    refresh(&mut page)?;
    assert!(page.confirm_file(held).is_err());
    let stale = begin(&mut page)?.choose(&path)?;
    refresh(&mut page)?;
    assert!(page.confirm_file(stale).is_err());
    let closed = begin(&mut page)?.choose(&path)?;
    drop(page);
    let mut next = open()?;
    let current = begin(&mut next)?.choose(&path)?;
    assert!(next.confirm_file(closed).is_err());
    a.manage_plugin(Revoke(key))?;
    assert!(next.confirm_file(current).is_err());
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn forgetting_the_device_after_the_picker_prevents_guest_dispatch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let mut page = block_on(a.open_plugin_page(key))?;
    let choice = begin(&mut page)?.choose(&path)?;
    a.forget_test_peer(choice.peer())?;
    let result = block_on(page.confirm_file(choice)?);
    assert!(page.apply(result).is_err());
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}
