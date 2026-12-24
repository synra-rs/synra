//! Exercise the native review from a guest button, including the cancel path.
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
    let offer = || {
        peer.snapshot()
            .transfers
            .iter()
            .find(|row| row.is_plugin() && row.file_name.contains("@acme/roundtrip"))
            .cloned()
    };
    for step in [
        Decision::Cancel,
        Decision::Change(Change::Offline),
        Decision::Send,
    ] {
        view.update(cx, |v, w, cx| v.focus_page(w, cx))?;
        click(cx, 5)?;
        ready(view, cx, "probe peer", |_| true).await?;
        until(view, cx, "automatic missing response", |v| {
            v.plugins
                .surface
                .as_ref()
                .and_then(|p| p.session())
                .and_then(|s| s.activation(9))
                .is_some()
        })
        .await?;
        draw(cx, "view-missing.png")?;
        click(cx, 6)?;
        ready(view, cx, "guest sync request", |_| true).await?;
        ensure!(view.read_with(cx, |v, _| {
            v.plugins.sync.as_ref().is_some_and(|plan| {
                plan.value.key().id.to_string() == "@acme/roundtrip"
                    && plan.value.target() == target
            })
        })?);
        draw(cx, "view-sync.png")?;
        key(cx, "end")?;
        key(cx, "home")?;
        key(cx, "enter")?;
        ensure!(view.read_with(cx, |v, _| v.plugins.sync.is_some())?);
        ensure!(offer().is_none());
        match step {
            Decision::Send => break,
            Decision::Change(change) => changes::interrupt(view, cx, change).await?,
            Decision::Cancel => {
                key(cx, "escape")?;
                ready(view, cx, "cancel guest sync", |_| true).await?;
                ensure!(view.read_with(cx, |v, _| v.plugins.sync.is_none())?);
            }
        }
    }
    click(cx, 2)?;
    until(view, cx, "guest plugin offer", |_| offer().is_some()).await?;
    let pending = offer().unwrap();
    ensure!(pending.status == TransferState::Pending && pending.received == 0);
    peer.transfer(TransferAction::Inspect(pending.id))?;
    until(view, cx, "guest package permissions", |_| {
        offer().is_some_and(|row| row.id == pending.id && row.status == TransferState::Reviewing)
    })
    .await?;
    peer.transfer(TransferAction::AcceptAndInstall(pending.id))?;
    ready(view, cx, "guest sync completion", |_| true).await?;
    until(view, cx, "guest bundle receipt", |_| {
        offer().is_some_and(|row| row.status == TransferState::Received)
    })
    .await?;
    ensure!(
        peer.snapshot()
            .plugins
            .installed
            .iter()
            .any(|card| card.key.id.as_str() == "@acme/roundtrip" && card.active)
    );
    ensure!(view.read_with(cx, |v, cx| {
        let expected =
            crate::language::language(cx).text("插件同步已完成。", "Plugin sync completed.");
        v.plugins
            .notice
            .as_deref()
            .is_some_and(|text| text.starts_with(expected))
    })?);
    println!("OK: missing reply, cancel and retry, host confirmation, receiver activated");
    Ok(())
}
