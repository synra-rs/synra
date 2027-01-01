//! Drive the same review and authorization controls used by a local install.
//! Only the operating-system picker is bypassed, with an isolated package.
use anyhow::{Result, ensure};
use gpui::{AsyncApp, WindowHandle};
use synra_host::{PluginLibrary, storage_fixture};

use super::{Workspace, pairing::until};
use crate::workspace::Page;
mod activation;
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
            return super::activate(view, cx, &key, steps);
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
        .spawn(async move { storage_fixture(&root, activation::ID) })
        .await?;
    let artifact = std::fs::read(&file)?;
    activation::run(view, file, cx, &draw, &click, &key).await?;
    sync::run(view, peer, cx, &draw, &click, &key).await?;
    activation::revoke(view, cx, &click).await?;
    draw(cx, "revoked.png")?;
    receive::run(view, peer.clone(), cx, &draw, &click, &key).await?;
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

// Exercise the real disclosure, its arrow-key navigation and key release.
fn more(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    down: usize,
) -> Result<()> {
    let primary = view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        let card = v.installed.index.current(library).unwrap();
        card.can_open() || !card.enabled
    })?;
    click(cx, 1 + usize::from(primary))?;
    for key in std::iter::repeat_n("down", down).chain(["enter"]) {
        gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            super::press_key(w, cx, key);
        })?;
    }
    Ok(())
}
