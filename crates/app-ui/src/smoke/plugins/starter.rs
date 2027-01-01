//! An external Starter build, installed only in the two temporary loopback profiles.
use super::external::has_text;
use super::*;
use std::path::PathBuf;
use synra_host::Host;

mod input;

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    package: PathBuf,
    peer: &Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    external::open(view, package, peer, false, cx, &draw, &click).await?;
    let main = view;
    let view = prepare_guest(cx).await?;
    draw(cx, "starter-computers.png")?;
    click(cx, 3)?;
    ready(view, cx, "Starter file recipients", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 100, "Pocket"))?);
    draw(cx, "starter-files.png")?;
    click(cx, 3)?;
    ready(view, cx, "Starter file back", |_| true).await?;
    click(cx, 4)?;
    ready(view, cx, "Starter selection", |_| true).await?;
    ensure!(
        view.read_with(cx, |v, _| has_text(v, 20, "Pocket"))?,
        "expected a selected computer"
    );
    click(cx, 4)?;
    // No manual refresh. A delivered event must wake just the page for its owner.
    until(view, cx, "Starter version response", |v| {
        has_text(v, 21, "对端已响应")
    })
    .await?;
    draw(cx, "starter-result.png")?;
    click(cx, 5)?;
    until(view, cx, "Starter unavailable platform", |v| {
        has_text(v, 21, "对端未开放")
    })
    .await?;
    draw(cx, "starter-unavailable.png")?;
    click(cx, 6)?;
    ready(view, cx, "Starter links", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 19, "链接"))?);
    input::run(view, peer, cx, &draw, &click, &key).await?;
    click(cx, 3)?;
    ready(view, cx, "Starter change target", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 4, "选择")
        && !has_text(v, 20, "Pocket")
        && v.plugins.editors.get(26).is_none())?);
    external::remove_peer(view, peer, cx).await?;
    click(cx, 4)?;
    ready(view, cx, "Starter reselect", |_| true).await?;
    click(cx, 4)?;
    until(view, cx, "Starter awaiting absent guest", |v| {
        has_text(v, 21, "等待对端回执")
    })
    .await?;
    // The paired peer remains available, but the guest cannot reply.
    until(view, cx, "Starter timeout without a manual refresh", |v| {
        has_text(v, 21, "未收到执行结果") && !v.plugins.busy()
    })
    .await?;
    draw(cx, "starter-timeout.png")?;
    println!("OK: Starter deadline restored the page with the peer plugin removed");
    key(cx, "escape")?;
    external::remove(main, cx).await?;
    println!(
        "OK: two Starter guests, keyboard selection, live result, refused platform and cleanup"
    );
    Ok(())
}
