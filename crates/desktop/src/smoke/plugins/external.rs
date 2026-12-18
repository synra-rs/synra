//! Install an independent package on both sides of a paired test profile.
use super::*;
use std::path::PathBuf;
use synra_host::{Host, PluginAction, PluginCard, view::Component};

fn grants(card: &PluginCard, keys: bool) -> Vec<String> {
    card.capabilities
        .iter()
        .filter(|cap| keys || !cap.name.starts_with("platform:"))
        .map(|cap| cap.name.clone())
        .collect()
}

async fn start_peer(
    view: WindowHandle<Workspace>,
    peer: &Host,
    package: PathBuf,
    keys: bool,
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
    peer.manage_plugin(PluginAction::Consent(card.key.clone(), grants(&card, keys)))?;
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

pub(super) fn has_text(v: &Workspace, node: u32, expected: &str) -> bool {
    let value = v
        .plugins
        .surface
        .as_ref()
        .and_then(|p| p.session())
        .and_then(|s| s.view())
        .and_then(|t| t.component(node));
    matches!(value, Some(Component::Text(text) | Component::Status(text)) if text.contains(expected))
}

fn manage(view: WindowHandle<Workspace>, cx: &mut AsyncApp, action: PluginAction) -> Result<()> {
    view.update(cx, |v, w, cx| {
        v.focus_page(w, cx);
        v.plugin_command(action, cx);
    })
}

fn current(view: WindowHandle<Workspace>, cx: &AsyncApp) -> Result<PluginCard> {
    view.read_with(cx, |v, _| {
        v.live.snapshot.as_ref().unwrap().plugins.installed[0].clone()
    })
}

pub(super) async fn open(
    view: WindowHandle<Workspace>,
    package: PathBuf,
    peer: &Host,
    keys: bool,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    start_peer(view, peer, package.clone(), keys, cx).await?;
    manage(view, cx, PluginAction::Review(package))?;
    ready(view, cx, "plugin package", |p| p.review.is_some()).await?;
    draw(
        cx,
        if keys {
            "hotkey-review.png"
        } else {
            "starter-review.png"
        },
    )?;
    click(cx, 2)?;
    ready(view, cx, "plugin install", |p| {
        p.installed.first().is_some_and(|c| c.has_view)
    })
    .await?;
    let card = current(view, cx)?;
    manage(
        view,
        cx,
        PluginAction::Consent(card.key.clone(), grants(&card, false)),
    )?;
    ready(view, cx, "plugin consent", |p| {
        p.installed.first().is_some_and(|c| c.approved)
    })
    .await?;
    manage(view, cx, PluginAction::Enable(current(view, cx)?.key))?;
    ready(view, cx, "plugin enable", |p| {
        p.installed.first().is_some_and(|c| c.active)
    })
    .await?;
    click(cx, 1)?;
    ready(view, cx, "plugin open", |_| true).await?;

    Ok(())
}

pub(super) async fn remove_peer(
    view: WindowHandle<Workspace>,
    peer: &Host,
    cx: &mut AsyncApp,
) -> Result<()> {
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

    Ok(())
}

pub(super) async fn remove(view: WindowHandle<Workspace>, cx: &mut AsyncApp) -> Result<()> {
    let retiring = cx.update(|cx| crate::guest::only_guest(cx));
    manage(view, cx, PluginAction::Revoke(current(view, cx)?.key))?;
    ready(view, cx, "plugin revoke", |p| {
        p.installed
            .first()
            .is_some_and(|c| !c.active && !c.approved)
    })
    .await?;
    if let Some(window) = retiring {
        for _ in 0..100 {
            if guest(cx).is_err() {
                break;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_millis(10))
                .await;
        }
        ensure!(guest(cx).is_err() && window.read_with(cx, |_, _| ()).is_err());
        println!("OK: revocation destroyed the native plugin window before uninstall");
    }
    manage(view, cx, PluginAction::Remove(current(view, cx)?.key))?;
    ready(view, cx, "plugin uninstall", |p| p.installed.is_empty()).await?;

    Ok(())
}
