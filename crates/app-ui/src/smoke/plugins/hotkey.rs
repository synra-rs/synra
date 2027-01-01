//! Use a real loopback pair. The only output goes to an in-memory recorder.
use super::{external::has_text, *};
use std::path::PathBuf;
use synra_host::Host;

async fn select(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    scenario: &'static str,
) -> Result<()> {
    click(cx, 3)?;
    ready(view, cx, "Hotkey selection", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 4, "Pocket"))?);
    view.read_with(cx, |v, _| {
        v.guest.as_ref().unwrap().timeline().report(scenario)
    })?
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    package: PathBuf,
    peer: &Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("requires a loopback pair");
    };
    let host = slot.get().ok_or_else(|| anyhow::anyhow!("missing host"))?;
    host.emulate_controller(true)?;
    peer.record_simulated_keys()?;
    external::open(view, package, peer, true, cx, &draw, &click).await?;
    let main = view;
    let first = prepare_guest(cx).await?;
    select(first, cx, &click, "hotkey-first").await?;
    ensure!(peer.simulated_keys()?.is_empty());
    first.update(cx, |v, w, cx| v.close_guest(w, cx))?;
    ensure!(guest(cx).is_err());
    click(cx, 1)?;
    ready(main, cx, "reopen Hotkey", |_| true).await?;
    let view = prepare_guest(cx).await?;
    ensure!(first.window_id() != view.window_id());
    draw(cx, "hotkey-computers.png")?;
    select(view, cx, &click, "hotkey-reopened").await?;
    ensure!(peer.simulated_keys()?.is_empty());
    draw(cx, "hotkey-board.png")?;
    click(cx, 5)?;
    until(view, cx, "Hotkey result", |v| {
        has_text(v, 200, "复制 · 已执行") && !v.plugins.busy()
    })
    .await?;
    ensure!(peer.simulated_keys()?.len() == 1);
    draw(cx, "hotkey-result.png")?;
    click(cx, 4)?;
    ready(view, cx, "Hotkey edit", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 22, "移动"))?);
    draw(cx, "hotkey-edit.png")?;
    click(cx, 4)?;
    ready(view, cx, "Hotkey columns", |_| true).await?;
    click(cx, 3)?;
    ready(view, cx, "Hotkey save", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| !has_text(v, 22, "移动")
        && !has_text(v, 2, "权限"))?);
    draw(cx, "hotkey-saved.png")?;
    ensure!(peer.simulated_keys()?.len() == 1);
    // Revoke from the management window with the guest still open.
    external::remove(main, cx).await?;
    external::remove_peer(main, peer, cx).await?;
    host.emulate_controller(false)?;
    println!("OK: Hotkey grid, one recorded shortcut, live reply, layout and cleanup");
    Ok(())
}
