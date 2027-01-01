//! Exercise the foreground host confirmation and verify the receiver activates the plugin.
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
    let target = peer.snapshot().local_id;
    let mut cancelled = None;
    for step in [
        Decision::Cancel,
        Decision::Change(Change::Disabled),
        Decision::Send,
    ] {
        more(view, cx, &click, 0)?;
        ensure!(
            view.read_with(cx, |v, _| v.plugins.choosing.is_some())?,
            "open sync picker"
        );
        draw(cx, "sync-picker.png")?;
        click(cx, 1)?;
        ready(view, cx, "status check", |_| true).await?;
        let current = view
            .read_with(cx, |v, _| {
                v.plugins
                    .sync
                    .as_ref()
                    .filter(|plan| plan.value.target() == target)
                    .map(|plan| plan.id)
            })?
            .ok_or_else(|| anyhow::anyhow!("wrong confirmation target"))?;
        draw(cx, "sync-confirm.png")?;
        if let Some(old) = cancelled {
            ensure!(old != current);
            view.update(cx, |v, w, cx| v.confirm_sync(old, w, cx))?;
            ensure!(view.read_with(cx, |v, _| {
                v.plugins.sync.as_ref().is_some_and(|c| c.id == current)
            })?);
        }
        cancelled = Some(current);
        key(cx, "enter")?;
        ensure!(!peer.snapshot().transfers.iter().any(|t| t.is_plugin()));
        match step {
            Decision::Send => break,
            Decision::Change(change) => changes::interrupt(view, cx, change).await?,
            Decision::Cancel => {
                key(cx, "escape")?;
                ensure!(view.read_with(cx, |v, _| v.plugins.sync.is_none())?);
            }
        }
    }
    click(cx, 2)?;
    until(view, cx, "waiting for plugin offer", |v| {
        v.plugins.error.is_some()
            || peer
                .snapshot()
                .transfers
                .iter()
                .any(|t| t.is_plugin() && t.status == TransferState::Pending)
    })
    .await?;
    let offer = peer
        .snapshot()
        .transfers
        .iter()
        .find(|t| t.is_plugin())
        .map(|t| t.id)
        .ok_or_else(|| anyhow::anyhow!("missing plugin transfer"))?;
    peer.transfer(TransferAction::Inspect(offer))?;
    until(view, cx, "verified permissions", |_| {
        peer.snapshot()
            .transfers
            .iter()
            .any(|t| t.id == offer && t.status == TransferState::Reviewing)
    })
    .await?;
    peer.transfer(TransferAction::AcceptAndInstall(offer))?;
    ready(view, cx, "send confirmed", |_| true).await?;
    until(view, cx, "verified plugin receipt", |_| {
        peer.snapshot()
            .transfers
            .iter()
            .any(|t| t.id == offer && t.status == TransferState::Received)
    })
    .await?;
    ensure!(
        peer.snapshot()
            .plugins
            .find_by_id(activation::ID)
            .is_some_and(|card| card.approved && card.enabled && card.active)
    );
    draw(cx, "sync-receipt.png")?;
    println!("OK: keyboard target selection, cancellation, confirmed receipt and activation");
    Ok(())
}
