use crate::workspace::Page;
use std::{path::Path, sync::Arc};

use anyhow::{Result, ensure};
use gpui::{AsyncApp, WindowHandle};
use synra_host::{Host, TransferState};

use super::{Workspace, pairing::until};

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    folder: &Path,
    peer: Arc<Host>,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let local = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().local_id)?;
    let file = folder.join("项目笔记.txt");
    let data = "Synra · 回环测试\n".repeat(8192);
    std::fs::write(&file, data.as_bytes())?;
    for accept in [false, true] {
        let source = file.clone();
        let peer = peer.clone();
        let send = cx
            .background_executor()
            .spawn(async move { peer.send_loopback_fixture(local, &source) });
        until(view, cx, "waiting for an attachment", |v| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .transfers
                .iter()
                .any(|t| t.status == TransferState::Pending)
        })
        .await?;
        draw(cx, "attention.png")?;
        let original = view.read_with(cx, |v, _| v.page)?;
        let id = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().transfers[0].id)?;
        key(cx, "enter")?;
        ensure!(
            view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().transfers[0]
                .status)?
                == TransferState::Pending
        );
        if accept {
            draw(cx, "attachment.png")?;
        }
        super::activate(view, cx, &key, if accept { 3 } else { 2 })?;
        ensure!(view.read_with(cx, |v, _| v.page == original)?);
        let expected = if accept {
            TransferState::Received
        } else {
            TransferState::Declined
        };
        until(view, cx, "keyboard attachment decision", |v| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .transfers
                .iter()
                .any(|t| t.id == id && t.status == expected)
        })
        .await?;
        ensure!(send.await.is_ok() == accept);
        if !accept {
            ensure!(!folder.join("Studio/inbox").exists());
            key(cx, "ctrl-2")?;
        }
    }
    key(cx, "ctrl-1")?;
    let path = view.read_with(cx, |v, _| {
        v.live.snapshot.as_ref().unwrap().transfers[0]
            .saved_path
            .clone()
    })?;
    ensure!(std::fs::read(path.unwrap())? == data.as_bytes());
    draw(cx, "received.png")?;
    super::activate(view, cx, &key, 1)?;
    until(view, cx, "browse saved attachments", |v| {
        v.live.inbox.as_ref().is_some_and(|i| !i.busy())
    })
    .await?;
    ensure!(
        view.read_with(cx, |v, _| v.live.inbox.as_ref().is_some_and(|i| {
            i.files
                .iter()
                .any(|f| f.name.as_ref() == "项目笔记.txt" && f.size == data.len() as u64)
        }))?,
        "saved attachment missing"
    );
    draw(cx, "inbox.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.live.inbox.is_none() && v.page == Page::Home)?);
    println!(
        "OK: home navigation, keyboard refusal, explicit approval, verified attachment and history"
    );
    Ok(())
}
