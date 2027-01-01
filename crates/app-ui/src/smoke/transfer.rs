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
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("missing host")
    };
    let folder_copy = folder.to_owned();
    let receiver = cx
        .background_executor()
        .spawn(async move {
            let host = slot.get().unwrap();
            host.install_receiver_fixture(&folder_copy)?;
            let library = host.snapshot().plugins.clone();
            Ok::<_, anyhow::Error>(library.find_by_id("@acme/files").unwrap().key.clone())
        })
        .await?;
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
            ensure!(!folder.join("Studio/plugin-files").exists());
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
    ensure!(view.read_with(cx, |v, _| v.page == Page::Home)?);
    super::remove_fixture(view, cx, receiver).await?;
    println!("OK: keyboard refusal, explicit approval and verified private attachment");
    Ok(())
}
