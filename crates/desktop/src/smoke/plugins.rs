//! Drive the same review and authorization controls used by a local install.
//! Only the operating-system picker is bypassed, with an isolated package.
use anyhow::{Result, ensure};
use gpui::{AsyncApp, WindowHandle};
use synra_host::{PluginLibrary, storage_fixture};

use super::{Workspace, pairing::until};
use crate::workspace::Page;
mod audit;
mod changes;
use changes::{Change, Decision};
mod external;
mod home;
mod hotkey;
use crate::model::home::Guide;
mod receive;
mod starter;
mod surface;
mod sync;
mod template;
mod updates;

fn guest(cx: &mut AsyncApp) -> Result<WindowHandle<Workspace>> {
    cx.update(|cx| crate::guest::only_guest(cx))
        .ok_or_else(|| anyhow::anyhow!("missing native plugin window"))
}

async fn prepare_guest(cx: &mut AsyncApp) -> Result<WindowHandle<Workspace>> {
    let handle = guest(cx)?;
    super::prepare(handle, cx).await?;
    // Hidden test windows have no OS focus. Drive the same activation
    // callback used by a visible window and wait for its authorized read.
    handle.update(cx, |v, _, cx| v.guest_activity(true, cx))?;
    ready(handle, cx, "activate plugin window", |_| true).await?;
    gpui::AnyWindowHandle::from(handle).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    Ok(handle)
}

async fn ready(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    name: &str,
    condition: impl Fn(&PluginLibrary) -> bool,
) -> Result<()> {
    until(view, cx, name, |v| {
        v.plugins.error.is_some()
            || (!v.plugins.busy()
                && v.live
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| condition(&s.plugins)))
    })
    .await?;
    let error = view.read_with(cx, |v, _| v.plugins.error.clone())?;
    ensure!(error.is_none(), "{name}: {error:?}");
    Ok(())
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    dir: &tempfile::TempDir,
    output: &std::path::Path,
    peer: &std::sync::Arc<synra_host::Host>,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    // Walk the sidebar by its list focus, independent of filters and plugin count.
    // Each scenario counts only the controls in the right pane.
    let click = |cx: &mut AsyncApp, steps: usize| {
        if let Some(window) = cx.update(|cx| crate::guest::only_guest(cx)) {
            window.update(cx, |v, w, cx| v.focus_page(w, cx))?;
            for _ in 0..steps {
                key(cx, "tab")?;
            }
            return key(cx, "enter");
        }
        let installed = view.read_with(cx, |v, _| {
            v.page == Page::Plugins
                && v.live
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.plugins.review.is_none())
        })?;
        if !installed {
            // Home plugin actions follow the inbox shortcut, except when a
            // live transfer replaces it with the pending decision controls.
            let inbox = view.read_with(cx, |v, _| {
                v.page == Page::Home
                    && v.live
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.transfers.iter().all(|task| !task.status.active()))
            })?;
            return super::activate(view, cx, &key, steps + usize::from(inbox));
        }
        view.update(cx, |v, w, cx| v.focus_page(w, cx))?;
        for _ in 0..12 {
            key(cx, "tab")?;
            if view.update(cx, |v, w, _| v.installed.list.is_focused(w))? {
                return super::activate(view, cx, &key, steps);
            }
        }
        anyhow::bail!("installed list was not reachable by Tab")
    };
    key(cx, "ctrl-3")?;
    ensure!(
        view.read_with(cx, |v, _| v.page == Page::Plugins)?,
        "plugin shortcut"
    );
    ready(view, cx, "empty profile", |p| {
        p.ready && p.installed.is_empty()
    })
    .await?;
    home::step(
        view,
        Guide::Install,
        "home-install.png",
        cx,
        &draw,
        &click,
        &key,
    )?;
    draw(cx, "plugins.png")?;
    if let Some(path) = std::env::var_os("SYNRA_STARTER_PACKAGE") {
        starter::run(view, path.into(), peer, cx, &draw, &click, &key).await?;
    }
    if let Some(path) = std::env::var_os("SYNRA_HOTKEY_PACKAGE") {
        hotkey::run(view, path.into(), peer, cx, &draw, &click).await?;
    }
    if let Some(path) = std::env::var_os("SYNRA_NATIVE_TEMPLATE_PACKAGE") {
        template::run(view, path.into(), cx, &draw, &click, &key).await?;
    }
    let root = dir.path().to_owned();
    let file = cx
        .background_executor()
        .spawn(async move { storage_fixture(&root, "@acme/activation-check") })
        .await?;
    let artifact = std::fs::read(&file)?;
    view.update(cx, |v, _, cx| v.review_plugin(file, cx))?;
    ready(view, cx, "package review", |p| p.review.is_some()).await?;
    draw(cx, "review.png")?;
    key(cx, "enter")?;
    ensure!(view.read_with(cx, |v, _| {
        !v.plugins.busy()
            && v.live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .installed
                .is_empty()
    })?);
    click(cx, 2)?;
    ready(view, cx, "installed without consent", |p| {
        p.review.is_none()
            && p.installed
                .first()
                .is_some_and(|c| !c.approved && !c.enabled)
    })
    .await?;
    let pending = view.read_with(cx, |v, _| {
        v.live.snapshot.as_ref().unwrap().plugins.installed[0]
            .key
            .clone()
    })?;
    home::step(
        view,
        Guide::Review(pending),
        "home-review.png",
        cx,
        &draw,
        &click,
        &key,
    )?;
    draw(cx, "installed.png")?;
    click(cx, 2)?;
    ensure!(
        view.read_with(cx, |v, _| v.plugins.draft.is_some())?,
        "open consent editor"
    );
    click(cx, 1)?;
    ensure!(
        view.read_with(cx, |v, _| v
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(_, g)| g.contains("storage:local:write")))?,
        "toggle"
    );
    draw(cx, "consent.png")?;
    click(cx, 3)?;
    ready(view, cx, "save consent", |p| {
        p.installed
            .first()
            .is_some_and(|c| c.approved && !c.enabled && c.capabilities[0].granted)
    })
    .await?;
    home::step(
        view,
        Guide::Manage,
        "home-manage.png",
        cx,
        &draw,
        &click,
        &key,
    )?;
    draw(cx, "approved.png")?;
    click(cx, 4)?;
    ensure!(view.read_with(cx, |v, _| matches!(
        v.plugins.confirm,
        Some(synra_host::PluginAction::Enable(_))
    ))?);
    draw(cx, "enable-confirm.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none() && !v.plugins.busy())?);
    click(cx, 4)?;
    click(cx, 2)?;
    ready(view, cx, "Wasm activation", |p| {
        p.installed.first().is_some_and(|c| c.active)
    })
    .await?;
    draw(cx, "active.png")?;
    sync::run(view, peer, cx, &draw, &click, &key).await?;
    receive::run(view, peer.clone(), cx, &draw, &click, &key).await?;
    click(cx, 2)?;
    ensure!(
        view.read_with(cx, |v, _| v.plugins.confirm.is_some())?,
        "revoke prompt"
    );
    click(cx, 2)?;
    ready(view, cx, "revocation", |p| {
        p.installed
            .first()
            .is_some_and(|c| !c.approved && !c.active && !c.enabled)
    })
    .await?;
    draw(cx, "revoked.png")?;
    std::fs::write(output.join("activation-check.synra"), artifact)?;
    println!("OK: package review, keyboard authorization, real Wasm activation and revocation");
    if let Some(component) = std::env::var_os("SYNRA_ROUNDTRIP_WASM") {
        let root = dir.path().to_owned();
        let package = cx
            .background_executor()
            .spawn(async move {
                synra_host::view_fixture(&root, std::path::Path::new(&component), "@acme/roundtrip")
            })
            .await?;
        surface::run(view, package, peer, cx, &draw, &click, &key).await?;
    }
    Ok(())
}
