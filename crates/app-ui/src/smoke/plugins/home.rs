//! Follow the same keyboard path as the user on disposable paired profiles.
use super::*;
use crate::model::{home::Guide, installed::Filter};
use synra_host::{PluginAction, PluginKey};

type View = WindowHandle<Workspace>;

pub(super) fn step(
    view: View,
    expected: Guide,
    screenshot: &str,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    key(cx, "ctrl-1")?;
    ensure!(
        view.read_with(cx, |v, _| v.home_model.guide == expected)?,
        "guide {expected:?}"
    );
    draw(cx, screenshot)?;
    click(cx, 1)?;
    ensure!(view.read_with(cx, |v, _| v.page == Page::Plugins
        && v.plugins.draft.is_none()
        && v.plugins.surface.is_none()
        && !v.plugins.busy())?);
    Ok(())
}

pub(super) async fn pin(
    view: View,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<PluginKey> {
    // The previous selection can still be the revoked headless plugin.
    let target = view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        library.find_by_id("@acme/roundtrip").unwrap().key.clone()
    })?;
    key(cx, "ctrl-1")?;
    ensure!(view.read_with(cx, |v, _| v.home_model.guide == Guide::Pending)?);
    // Successfully synced packages are already installed. History is read-only.
    click(cx, 1)?;
    ensure!(
        view.read_with(cx, |v, _| v.installed.index.filter == Filter::Pending
            && v.installed.index.len() == 2)?
    );
    view.update(cx, |v, w, cx| v.select_installed(&target, w, cx))?;
    click(cx, 3)?;
    ready(view, cx, "pin without granting", |lib| {
        lib.installed
            .iter()
            .any(|p| p.key == target && p.favorite && !p.approved)
    })
    .await?;
    key(cx, "ctrl-1")?;
    draw(cx, "home-pending.png")?;
    // Favorites come first. Unpin precedes the shortcut.
    click(cx, 2)?;
    ensure!(
        view.read_with(cx, |v, _| v.page == Page::Plugins
            && v.plugins.surface.is_none()
            && v.plugins.draft.is_none()
            && v.installed.index.selected(target.id.as_str())
            && !v.installed.index.filtered())?,
        "unapproved favorite must open details"
    );
    Ok(target)
}

pub(super) async fn launch(
    view: View,
    previous: &PluginKey,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    key(cx, "ctrl-1")?;
    view.update(cx, |v, w, cx| v.favorite_action(previous, false, w, cx))?;
    ensure!(
        view.read_with(cx, |v, _| v.page == Page::Home && !v.plugins.busy())?,
        "stale pin launched"
    );
    draw(cx, "home-active.png")?;
    gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.simulate_next_frame(cx))?;
    view.read_with(cx, |v, _| check_projection(v))??;
    click(cx, 1)?;
    ready(view, cx, "unpin from home", |lib| {
        lib.installed.iter().all(|p| !p.favorite)
    })
    .await?;
    ensure!(view.read_with(cx, |v, _| v.home_model.favorite_count() == 0)?);
    key(cx, "ctrl-3")?;
    click(cx, 3)?;
    ready(view, cx, "pin enabled guest", |lib| {
        lib.installed.iter().any(|p| p.favorite && p.active)
    })
    .await?;
    key(cx, "ctrl-1")?;
    click(cx, 2)?;
    ready(view, cx, "open pinned guest", |_| true).await?;
    ensure!(view.read_with(cx, |v, _| v.page == Page::Plugins
        && v.plugins.surface.is_none())?);
    ensure!(guest(cx)?.read_with(cx, |v, _| v.guest_binding().is_some())?);
    Ok(())
}

pub(super) async fn disable(
    view: View,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    more(view, cx, click, 4)?;
    ensure!(view.read_with(cx, |v, _| matches!(
        v.plugins.confirm,
        Some(synra_host::PluginAction::Disable(_))
    ))?);
    draw(cx, "disable-confirm.png")?;
    click(cx, 1)?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none() && !v.plugins.busy())?);
    more(view, cx, click, 4)?;
    click(cx, 2)?;
    ready(view, cx, "disable pinned guest", |lib| {
        lib.installed.iter().any(|p| p.favorite && !p.enabled)
    })
    .await?;
    key(cx, "ctrl-1")?;
    draw(cx, "home-disabled.png")?;
    click(cx, 2)?;
    let target = view.read_with(cx, |v, _| {
        ensure!(v.page == Page::Plugins && v.plugins.surface.is_none());
        let p = v
            .installed
            .index
            .current(&v.live.snapshot.as_ref().unwrap().plugins)
            .unwrap();
        ensure!(p.favorite && !p.active && !p.enabled);
        Ok::<_, anyhow::Error>(p.key.clone())
    })??;
    let prompt = |cx: &mut AsyncApp| -> Result<()> {
        more(view, cx, click, 4)?;
        ensure!(view.read_with(cx, |v, _| matches!(
            &v.plugins.confirm,
            Some(PluginAction::Remove(key)) if key == &target
        ))?);
        Ok(())
    };
    prompt(cx)?;
    key(cx, "enter")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_some() && !v.plugins.busy())?);
    draw(cx, "remove-confirm.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none())?);
    prompt(cx)?;
    click(cx, 1)?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none())?);

    // The paired smoke run owns a temporary profile. An occupied staging
    // slot must remain untouched, as must the installation and its pin.
    let crate::Source::Live(config, _) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("expected an isolated host");
    };
    ensure!(target.id.as_str() == "@acme/roundtrip");
    let occupied = config
        .directory
        .join(".install-staging/removing-acme+roundtrip");
    drop(std::fs::File::create_new(&occupied)?);
    prompt(cx)?;
    click(cx, 2)?;
    until(view, cx, "refused uninstall", |v| {
        !v.plugins.busy() && v.plugins.error.is_some()
    })
    .await?;
    ensure!(view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        v.installed
            .index
            .current(library)
            .is_some_and(|p| p.key == target && p.favorite && p.approved && !p.enabled)
    })?);
    draw(cx, "remove-refused.png")?;
    std::fs::remove_file(occupied)?;
    prompt(cx)?;
    click(cx, 2)?;
    ready(view, cx, "remove pinned guest", |lib| {
        lib.installed.iter().all(|p| p.key.id != target.id)
    })
    .await?;
    key(cx, "ctrl-1")?;
    view.update(cx, |v, w, cx| v.favorite_action(&target, false, w, cx))?;
    ensure!(view.read_with(cx, |v, _| v.page == Page::Home
        && v.home_model.favorite_count() == 0
        && v.plugins.surface.is_none())?);
    draw(cx, "home-removed.png")?;
    println!("OK: home guide, pending and active favorites, stale clicks, disable and uninstall");
    Ok(())
}

fn check_projection(v: &Workspace) -> Result<()> {
    use std::sync::Arc;
    use synra_host::diagnostics::Event;
    let crate::Source::Live(_, slot) = &v.source else {
        unreachable!()
    };
    let events = slot.get().unwrap().diagnostics().after(0);
    let mut frames = events.iter().filter(|e| e.event == Event::HomeReady);
    let frame = frames
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing home frame"))?;
    ensure!(frames.next().is_none(), "duplicate home frames");
    println!(
        "OK: first live home frame at {} ms on host journal",
        frame.elapsed_ms
    );

    // Simulate reachability changes without interrupting the real two-host session.
    let mut snap = (**v.live.snapshot.as_ref().unwrap()).clone();
    let mut home = crate::model::home::Home::default();
    let library = Arc::make_mut(&mut snap.plugins);
    library.installed = library
        .installed
        .iter()
        .filter(|p| p.active)
        .cloned()
        .collect();
    snap.nearby = Arc::default();
    for device in Arc::make_mut(&mut snap.devices) {
        device.online = false;
    }
    home.refresh(&snap, false);
    ensure!(home.guide == Guide::Offline);
    let peer = snap
        .devices
        .iter()
        .find(|d| d.paired && !d.blocked)
        .unwrap();
    Arc::make_mut(&mut snap.nearby).insert(peer.device_id);
    home.refresh(&snap, false);
    ensure!(home.guide == Guide::Ready);
    home.refresh(&snap, true);
    ensure!(home.guide == Guide::Manage);
    snap.plugins = Arc::default();
    home.refresh(&snap, false);
    ensure!(home.guide == Guide::Waiting);
    Arc::make_mut(&mut snap.plugins).error = Some("offline".into());
    home.refresh(&snap, false);
    ensure!(home.guide == Guide::PluginError);
    snap.notice = Some(Event::DeviceRead);
    home.refresh(&snap, false);
    ensure!(home.guide == Guide::DeviceError);
    Ok(())
}
