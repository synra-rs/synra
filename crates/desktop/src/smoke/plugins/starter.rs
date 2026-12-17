//! An external Starter build, installed only in the two temporary loopback profiles.
use super::*;
use std::path::PathBuf;
use synra_host::{Host, PluginAction, PluginCard, view::Component};

mod input;

fn grants(card: &PluginCard) -> Vec<String> {
    card.capabilities
        .iter()
        .filter(|cap| !cap.name.starts_with("platform:"))
        .map(|cap| cap.name.clone())
        .collect()
}

async fn start_peer(
    view: WindowHandle<Workspace>,
    peer: &Host,
    package: PathBuf,
    cx: &mut AsyncApp,
) -> Result<()> {
    let wait = |phase: fn(&PluginCard) -> bool| {
        peer.snapshot().plugins.installed.first().is_some_and(phase)
    };
    peer.manage_plugin(PluginAction::Review(package))?;
    until(view, cx, "peer review", |_| {
        peer.snapshot().plugins.review.is_some()
    })
    .await?;
    let token = peer.snapshot().plugins.review.as_ref().unwrap().request;
    peer.manage_plugin(PluginAction::Install(token))?;
    until(view, cx, "peer install", |_| wait(|c| c.has_view)).await?;
    let card = peer.snapshot().plugins.installed.first().unwrap().clone();
    peer.manage_plugin(PluginAction::Consent(card.key.clone(), grants(&card)))?;
    until(view, cx, "peer consent", |_| wait(|c| c.approved)).await?;
    let key = peer
        .snapshot()
        .plugins
        .installed
        .first()
        .unwrap()
        .key
        .clone();
    peer.manage_plugin(PluginAction::Enable(key))?;
    until(view, cx, "peer activation", |_| wait(|c| c.active)).await
}

fn has_text(v: &Workspace, node: u32, expected: &str) -> bool {
    let value = v
        .plugins
        .surface
        .as_ref()
        .and_then(|p| p.session())
        .and_then(|s| s.view())
        .and_then(|t| t.component(node));
    matches!(value, Some(Component::Text(text) | Component::Status(text)) if text.contains(expected))
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    package: PathBuf,
    peer: &Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    start_peer(view, peer, package.clone(), cx).await?;
    let manage = |cx: &mut AsyncApp, action| {
        view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            v.plugin_command(action, cx);
        })
    };
    let current = |cx: &AsyncApp| {
        view.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .installed
                .first()
                .unwrap()
                .clone()
        })
    };
    manage(cx, PluginAction::Review(package))?;
    ready(view, cx, "Starter package", |p| p.review.is_some()).await?;
    draw(cx, "starter-review.png")?;
    click(cx, 2)?;
    ready(view, cx, "Starter install", |p| {
        p.installed.first().is_some_and(|c| c.has_view)
    })
    .await?;
    let card = current(cx)?;
    manage(cx, PluginAction::Consent(card.key.clone(), grants(&card)))?;
    ready(view, cx, "Starter consent", |p| {
        p.installed.first().is_some_and(|c| c.approved)
    })
    .await?;
    manage(cx, PluginAction::Enable(current(cx)?.key))?;
    ready(view, cx, "Starter enable", |p| {
        p.installed.first().is_some_and(|c| c.active)
    })
    .await?;
    click(cx, 3)?;
    ready(view, cx, "Starter open", |_| true).await?;
    draw(cx, "starter-computers.png")?;
    click(cx, 5)?;
    ready(view, cx, "Starter selection", |_| true).await?;
    ensure!(
        view.read_with(cx, |v, _| has_text(v, 20, "Pocket"))?,
        "expected a selected computer"
    );
    click(cx, 6)?;
    // No manual refresh. A delivered event must wake just the page for its owner.
    until(view, cx, "Starter version response", |v| {
        has_text(v, 21, "对端已响应")
    })
    .await?;
    draw(cx, "starter-result.png")?;
    click(cx, 7)?;
    until(view, cx, "Starter unavailable platform", |v| {
        has_text(v, 21, "对端未开放")
    })
    .await?;
    draw(cx, "starter-unavailable.png")?;
    click(cx, 8)?;
    ready(view, cx, "Starter links", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 19, "链接"))?);
    input::run(view, peer, cx, &draw, &click, &key).await?;
    click(cx, 5)?;
    ready(view, cx, "Starter change target", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| has_text(v, 4, "选择")
        && !has_text(v, 20, "Pocket")
        && v.plugins.editors.get(26).is_none())?);
    let peer_key = || {
        peer.snapshot()
            .plugins
            .installed
            .first()
            .unwrap()
            .key
            .clone()
    };
    peer.manage_plugin(PluginAction::Revoke(peer_key()))?;
    until(view, cx, "peer revoke", |_| {
        peer.snapshot()
            .plugins
            .installed
            .first()
            .is_some_and(|c| !c.approved && !c.active)
    })
    .await?;
    peer.manage_plugin(PluginAction::Remove(peer_key()))?;
    until(view, cx, "peer remove", |_| {
        peer.snapshot().plugins.installed.is_empty()
    })
    .await?;
    click(cx, 5)?;
    ready(view, cx, "Starter reselect", |_| true).await?;
    click(cx, 6)?;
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
    manage(cx, PluginAction::Revoke(current(cx)?.key))?;
    ready(view, cx, "Starter revoke", |p| {
        p.installed
            .first()
            .is_some_and(|c| !c.active && !c.approved)
    })
    .await?;
    manage(cx, PluginAction::Remove(current(cx)?.key))?;
    ready(view, cx, "Starter uninstall", |p| p.installed.is_empty()).await?;
    println!(
        "OK: two Starter guests, keyboard selection, live result, refused platform and cleanup"
    );
    Ok(())
}
