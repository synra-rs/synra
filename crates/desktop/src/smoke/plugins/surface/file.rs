//! Exercise the guest, trusted panel and peer consent, optionally through Windows.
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
    let dir = if picker::enabled() {
        picker::dismissals(view, cx, &click).await?;
        tempfile::tempdir_in(picker::output()?)?
    } else {
        tempfile::tempdir()?
    };
    let name = "旅行清单.txt";
    let path = dir.path().join(name);
    let contents = "车票、充电器、雨伞";
    std::fs::write(&path, contents)?;
    let target = peer.snapshot().local_id;
    let mut cancelled = None;
    for step in [
        Decision::Cancel,
        Decision::Change(Change::Renamed),
        Decision::Send,
    ] {
        view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            if !picker::enabled() || !matches!(step, Decision::Send) {
                v.plugins.smoke_selection = Some(path.clone());
            }
        })?;
        click(cx, 4)?;
        ensure!(
            view.read_with(cx, |v, _| v.plugins.busy())?,
            "file action was not dispatched"
        );
        ready(view, cx, "file dialog", |_| true).await?;
        if picker::enabled() {
            view.update(cx, |v, _, cx| v.guest_activity(true, cx))?;
        }
        let current = view
            .read_with(cx, |v, _| {
                v.plugins
                    .file
                    .as_ref()
                    .filter(|review| {
                        review.value.file_name() == name && review.value.peer() == target
                    })
                    .map(|review| review.id)
            })?
            .ok_or_else(|| anyhow::anyhow!("missing trusted confirmation"))?;
        draw(cx, "view-file.png")?;
        if let Some(old) = cancelled {
            ensure!(old != current);
            view.update(cx, |v, w, cx| {
                v.resolve_file(old, true, w, cx);
                v.resolve_file(old, false, w, cx);
            })?;
            ensure!(view.read_with(cx, |v, _| {
                v.plugins.file.as_ref().is_some_and(|c| c.id == current)
            })?);
        }
        cancelled = Some(current);
        for direction in ["pagedown", "end", "pageup", "home"] {
            key(cx, direction)?;
        }
        key(cx, "enter")?;
        ensure!(view.read_with(cx, |v, _| v.plugins.file.is_some())?);
        ensure!(
            !peer
                .snapshot()
                .transfers
                .iter()
                .any(|row| row.file_name.as_ref() == name)
        );
        match step {
            Decision::Send => break,
            Decision::Change(change) => changes::interrupt(view, cx, change).await?,
            Decision::Cancel => {
                key(cx, "escape")?;
                ready(view, cx, "cancel file", |_| true).await?;
                ensure!(view.read_with(cx, |v, _| v.plugins.file.is_none())?);
            }
        }
    }
    // Cancel, then confirm.
    click(cx, 2)?;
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
    // No click or manual refresh between acceptance and rendering the receipt.
    until(view, cx, "automatic receipt", |v| {
        matches!(v.plugins.surface.as_ref()
            .and_then(|p| p.session()).and_then(|s| s.view())
            .and_then(|tree| tree.component(50)),
            Some(Component::Status(text)) if text.starts_with("已送达"))
    })
    .await?;
    draw(cx, "view-receipt.png")?;
    println!("OK: guest file confirmation, byte comparison and automatic receipt");
    click(cx, 1)?;
    ready(view, cx, "manual refresh after receipt", |_| true).await?;
    Ok(())
}
