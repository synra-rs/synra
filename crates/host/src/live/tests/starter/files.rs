//! Two Starter installations transfer files without any other plugin.
mod receipts;

use super::*;
use crate::{RequestId, TransferAction, TransferState};
use std::{fs, path::Path};

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn missing_grants_do_not_expose_a_picker() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "solo"))?;
    let key = start(&host, false)?;
    let mut page = block_on(host.open_plugin_page(key))?;
    press(&mut page, 80)?;
    assert!(text(&page, 84).contains("请在插件管理"));
    assert!(page.session().unwrap().activation(101).is_none());
    press(&mut page, 82)?;
    assert!(text(&page, 4).contains("未授权"));
    Ok(())
}

fn offer(page: &mut PluginPage, receiver: &Host, path: &Path) -> Result<RequestId> {
    let button = page
        .session()
        .unwrap()
        .activation(101)
        .expect("file picker");
    assert!(page.activate(&button).is_err());
    let dialog = page
        .begin_file(&button)?
        .expect("file selection")
        .prepare()?;
    let choice = dialog.choose(path)?;
    assert_eq!(choice.peer(), receiver.snapshot().local_id);
    assert!(
        receiver
            .snapshot()
            .transfers
            .iter()
            .all(|t| !t.status.active())
    );
    let update = block_on(page.confirm_file(choice)?);
    page.apply(update)?;
    assert!(!text(page, 88).contains("已送达"));
    assert!(page.session().unwrap().activation(101).is_none());
    let snapshot = wait(receiver, |s| {
        s.transfers
            .iter()
            .any(|t| t.status == TransferState::Pending)
    });
    let task = snapshot
        .transfers
        .iter()
        .find(|t| t.status == TransferState::Pending)
        .unwrap();
    assert_eq!(task.received, 0);
    assert!(!task.is_plugin());
    Ok(task.id)
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn sender_can_reopen_cancel_and_send_again_to_starter() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = start(&a, true)?;
    let receiver = start(&b, true)?;
    discover(&a, &b)?;
    let file = dir.path().join("旅行清单.synra");
    fs::write(&file, "test only")?;
    let open = || -> Result<PluginPage> {
        let mut page = block_on(a.open_plugin_page(key.clone()))?;
        press(&mut page, 80)?;
        Ok(page)
    };
    let mut page = open()?;
    let first = offer(&mut page, &b, &file)?;
    drop(page);
    let mut page = open()?;
    let changes = page.take_changes().unwrap();
    assert!(text(&page, 87).ends_with(&b.snapshot().local_id.to_string()[28..]));
    press(&mut page, 89)?;
    panel::result(&mut page, &changes, 88, "已取消")?;
    let stopped = wait(&b, |s| {
        s.transfers
            .iter()
            .any(|t| t.id == first && !t.status.active())
    });
    assert!(stopped.transfers.iter().all(|t| t.saved_path.is_none()));

    press(&mut page, 90)?;
    let second = offer(&mut page, &b, &file)?;
    b.transfer(TransferAction::Accept(second))?;
    panel::result(&mut page, &changes, 88, "已送达")?;
    assert!(text(&page, 88).contains("9 / 9"));
    assert!(page.session().unwrap().activation(89).is_none());
    let saved = b
        .snapshot()
        .transfers
        .iter()
        .find(|file| file.id == second)
        .unwrap()
        .clone();
    assert_eq!(saved.recipient(), Some(&receiver.id));
    assert_eq!(fs::read_to_string(saved.saved_path.unwrap())?, "test only");
    assert_eq!(b.snapshot().plugins.installed.len(), 1);
    Ok(())
}
