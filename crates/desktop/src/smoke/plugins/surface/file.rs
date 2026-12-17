//! Only the OS picker is replaced. Exercise the guest, trusted panel and peer consent.
use super::*;
use synra_host::{Host, TransferAction, TransferState};

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    peer: &Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let name = "旅行清单.txt";
    let path = dir.path().join(name);
    let contents = "车票、充电器、雨伞";
    std::fs::write(&path, contents)?;
    let target = peer.snapshot().local_id;
    for send in [false, true] {
        view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            v.plugins.smoke_selection = Some(path.clone());
        })?;
        click(cx, 7)?;
        ready(view, cx, "file dialog", |_| true).await?;
        ensure!(
            view.read_with(cx, |v, _| v
                .plugins
                .file
                .as_ref()
                .is_some_and(|file| file.file_name() == name && file.peer() == target))?,
            "missing trusted confirmation"
        );
        draw(cx, "view-file.png")?;
        key(cx, "enter")?;
        ensure!(view.read_with(cx, |v, _| v.plugins.file.is_some())?);
        ensure!(
            !peer
                .snapshot()
                .transfers
                .iter()
                .any(|row| row.file_name.as_ref() == name)
        );
        if !send {
            key(cx, "escape")?;
            ready(view, cx, "cancel file", |_| true).await?;
            ensure!(view.read_with(cx, |v, _| v.plugins.file.is_none())?);
        }
    }
    // Package chooser, two installed plugins, cancel, then confirm.
    click(cx, 5)?;
    ready(view, cx, "confirm file", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| v.plugins.file.is_none())?);
    until(view, cx, "file offer", |_| {
        peer.snapshot()
            .transfers
            .iter()
            .any(|row| row.file_name.as_ref() == name && row.status == TransferState::Pending)
    })
    .await?;
    let offer = peer
        .snapshot()
        .transfers
        .iter()
        .find(|row| row.file_name.as_ref() == name)
        .unwrap()
        .clone();
    ensure!(offer.received == 0);
    peer.transfer(TransferAction::Accept(offer.id))?;
    until(view, cx, "file receipt", |_| {
        peer.snapshot()
            .transfers
            .iter()
            .any(|row| row.id == offer.id && row.status == TransferState::Received)
    })
    .await?;
    let snapshot = peer.snapshot();
    let row = snapshot
        .transfers
        .iter()
        .find(|row| row.id == offer.id)
        .unwrap();
    ensure!(std::fs::read_to_string(row.saved_path.as_ref().unwrap())? == contents);
    // The receipt can reach the sender just after the receiver has saved the file.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        click(cx, 4)?;
        ready(view, cx, "read status", |_| true).await?;
        if view.read_with(cx, |v, _| {
            matches!(v.plugins.surface.as_ref()
            .and_then(|p| p.session()).and_then(|s| s.view())
            .and_then(|tree| tree.component(30)),
            Some(Component::Status(text)) if text.starts_with("已送达"))
        })? {
            break;
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "missing guest receipt"
        );
        cx.background_executor()
            .timer(std::time::Duration::from_millis(50))
            .await;
    }
    draw(cx, "view-receipt.png")?;
    println!("OK: file dialog fixture, cancel, confirmed guest transfer and byte comparison");
    Ok(())
}
