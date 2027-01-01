//! Opt-in native renderer checks. Live tests own both temporary profiles.
mod device;
mod list;
mod pairing;
mod plugins;
mod pointer;
pub(crate) mod registry;
mod transfer;
use crate::workspace::Workspace;
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, EntityInputHandler, Focusable, Keystroke, WindowHandle, px, size,
};
use std::{path::PathBuf, time::Duration};

/// GPUI buttons commit on key release. A key-down alone only starts the press.
pub(crate) fn press_key(w: &mut gpui::Window, cx: &mut gpui::App, name: &'static str) {
    let keystroke = Keystroke::parse(name).unwrap();
    w.dispatch_keystroke(keystroke.clone(), cx);
    w.dispatch_event(
        gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
        cx,
    );
}

/// Count content controls from the end of the header. Verify actual keyboard
/// traversal whenever a page action has restored focus to its navigation tab.
fn activate(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
    steps: usize,
) -> Result<()> {
    let header = view.update(cx, |v, w, _| {
        if v.home_focus.is_focused(w) {
            3
        } else if v.plugin_focus.is_focused(w) {
            1
        } else {
            0
        }
    })?;
    for _ in 0..header {
        key(cx, "tab")?;
    }
    if header != 0 {
        ensure!(
            view.update(cx, |v, w, _| v.settings_focus.is_focused(w))?,
            "unexpected header focus order"
        );
    }
    for _ in 0..steps {
        key(cx, "tab")?;
    }
    key(cx, "enter")
}

pub fn source(capture: bool) -> Result<(crate::Source, Option<std::sync::Arc<tempfile::TempDir>>)> {
    let pair = std::env::args_os().skip(1).eq(["--smoke-pair"]);
    #[cfg(windows)]
    let pair = pair || crate::smoke_lifecycle();
    if !capture || !pair {
        return Ok((crate::options()?, None));
    }
    let dir = tempfile::tempdir()?;
    let config = pairing::profile(&dir, "Studio");
    #[cfg(windows)]
    let config = if crate::smoke_lifecycle() {
        crate::HostConfig {
            display_name: None,
            ..config
        }
    } else {
        config
    };
    let source = crate::Source::Live(config, Default::default());
    #[cfg(windows)]
    if crate::smoke_lifecycle()
        && let crate::Source::Live(config, slot) = &source
    {
        // Model incomplete sessions only inside this temporary profile.
        for _ in 0..if crate::smoke_exit() { 3 } else { 1 } {
            let mut prior = synra_host::Profile::claim(config.clone())?.unwrap();
            ensure!(!prior.begin_desktop().plugins_paused());
        }
        if !crate::smoke_exit() {
            let path = config.directory.join("冷启动 未读取.synra");
            slot.opens.admit(crate::opening::Open::new(&path)?)?;
        }
    }
    Ok((source, Some(std::sync::Arc::new(dir))))
}

/// Remove exactly the fixture installed by this scenario before the next
/// scenario inspects the library. Revocation changes the plugin revision.
async fn remove_fixture(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    key: synra_host::PluginKey,
) -> Result<()> {
    use synra_host::PluginAction::{Remove, Revoke};
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("missing loopback host")
    };
    let id = key.id.clone();
    let worker = slot.clone();
    cx.background_executor()
        .spawn(async move { worker.get().unwrap().manage_plugin(Revoke(key)) })
        .await?;
    let library = |v: &Workspace| v.live.snapshot.as_ref().unwrap().plugins.clone();
    pairing::until(view, cx, "fixture revocation", |v| {
        library(v)
            .find_by_id(id.as_str())
            .is_some_and(|p| !p.approved && !p.enabled)
    })
    .await?;
    let revoked = view.read_with(cx, |v, _| {
        library(v).find_by_id(id.as_str()).unwrap().key.clone()
    })?;
    cx.background_executor()
        .spawn(async move { slot.get().unwrap().manage_plugin(Remove(revoked)) })
        .await?;
    pairing::until(view, cx, "fixture removal", |v| {
        library(v).find_by_id(id.as_str()).is_none()
    })
    .await
}

async fn prepare(handle: WindowHandle<Workspace>, cx: &mut AsyncApp) -> Result<()> {
    let window = AnyWindowHandle::from(handle);
    // A hidden Win32 window defers its initial placement until shown.
    window.update(cx, |_, w, _| w.resize(size(px(1040.), px(720.))))?;
    for _ in 0..500 {
        if !handle.read_with(cx, |view, _| view.loading())?
            && window.update(cx, |_, w, _| {
                let viewport = w.viewport_size();
                viewport.width >= px(860.) && viewport.height >= px(600.)
            })?
        {
            return Ok(());
        }
        cx.background_executor()
            .timer(Duration::from_millis(10))
            .await;
    }
    let loading = handle.read_with(cx, |view, _| view.loading())?;
    let viewport = window.update(cx, |_, w, _| w.viewport_size())?;
    anyhow::bail!("timed out preparing the hidden viewport: {viewport:?}, loading={loading}")
}

pub async fn run(
    handle: WindowHandle<Workspace>,
    path: PathBuf,
    fixture: Option<&tempfile::TempDir>,
    cx: &mut AsyncApp,
) -> Result<()> {
    prepare(handle, cx).await?;
    std::fs::create_dir_all(&path)?;
    let draw = |cx: &mut AsyncApp, name: &str| -> Result<()> {
        let guest = cx.update(|cx| crate::guest::only_guest(cx));
        let target = AnyWindowHandle::from(guest.unwrap_or(handle));
        let image = target.update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??;
        ensure!(
            image.width() >= 860 && image.height() >= 600,
            "unexpected render size {:?}",
            image.dimensions()
        );
        let ui = cx.update(|cx| synra_ui::palette::current(cx));
        let colors = if guest.is_some() {
            [ui.surface, ui.screen]
        } else if handle.read_with(cx, |v, _| v.live.incoming.is_some())? {
            [ui.surface, ui.line]
        } else if handle.read_with(cx, |v, _| v.live.confirm.is_some())? {
            [ui.surface, ui.selected]
        } else {
            [ui.screen, ui.primary_deep]
        };
        for color in colors {
            let rgb = color.to_be_bytes();
            ensure!(
                image.pixels().any(|p| p.0[..3] == rgb[1..]),
                "{name}: missing palette color {color:06x}"
            );
        }
        image.save(path.join(name))?;
        Ok(())
    };
    let key = |cx: &mut AsyncApp, name: &'static str| -> Result<()> {
        let target = |cx: &mut AsyncApp| {
            AnyWindowHandle::from(
                cx.update(|cx| crate::guest::only_guest(cx))
                    .unwrap_or(handle),
            )
        };
        target(cx).update(cx, |_, w, cx| {
            // A hidden window has no frame loop. Apply queued snapshots and
            // restore focus after a dismissed prompt before the next key.
            w.draw(cx).clear(cx);
            press_key(w, cx, name)
        })?;
        // Escape may have destroyed the original window.
        target(cx).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
        Ok(())
    };
    if let Some(dir) = fixture {
        // Only the hidden loopback profile receives synthetic foreground status.
        handle.update(cx, |v, _, _| v.simulate_prompt_foreground = true)?;
        let peer = pairing::run(handle, dir, cx, &draw, &key).await?;
        pointer::run(handle, dir, &peer, cx, &draw, &key).await?;
        let result = plugins::run(handle, dir, &path, &peer, cx, draw, key).await;
        cx.background_executor()
            .spawn(async move { peer.shutdown(std::time::Duration::from_secs(3)) })
            .await?;
        return result;
    }
    let count = handle.read_with(cx, |view, _| view.devices.total())?;
    ensure!(count >= 8, "smoke check needs at least eight devices");
    draw(cx, "devices.png")?;
    key(cx, "down")?;
    ensure!(
        handle.read_with(cx, |view, _| view.devices.position() == Some(1))?,
        "arrow navigation failed"
    );
    // A compact initial viewport focuses the list. Use the same search shortcut
    // as a keyboard user after the hidden window has reached its final size.
    key(cx, "ctrl-f")?;
    ensure!(
        handle.update(cx, |v, w, cx| v.field.focus_handle(cx).is_focused(w))?,
        "search shortcut failed"
    );
    handle.update(cx, |view, w, cx| {
        view.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, "手机", w, cx)
        });
    })?;
    ensure!(
        handle.read_with(cx, |view, _| !view.devices.is_empty()
            && view.devices.len() < count)?,
        "search failed"
    );
    draw(cx, "search.png")?;
    if handle.read_with(cx, |v, _| v.theme.forced == Some(synra_host::Theme::System))? {
        let selection = |v: &Workspace| (v.devices.len(), v.devices.current().map(|c| c.device_id));
        let before = handle.read_with(cx, |v, _| selection(v))?;
        ensure!(before.1.is_some());
        let original = handle.update(cx, |_, w, _| w.appearance())?;
        for (appearance, name) in [
            (gpui::WindowAppearance::Dark, "search-dark.png"),
            (gpui::WindowAppearance::Light, "search-light.png"),
        ] {
            handle.update(cx, |v, _, cx| v.system_theme_changed(appearance, cx))?;
            draw(cx, name)?;
            ensure!(handle.read_with(cx, |v, _| selection(v))? == before);
        }
        handle.update(cx, |v, _, cx| v.system_theme_changed(original, cx))?;
        println!("OK: selected device and query survived simulated system changes");
    }
    key(cx, "escape")?;
    ensure!(
        handle.read_with(cx, |view, _| view.devices.len() == count)?,
        "clear failed"
    );
    if count == synra_host::Catalog::MAX_SAMPLE {
        list::exercise(handle, cx, &key, &draw)?;
    }
    handle.update(cx, |view, w, cx| {
        view.navigate(crate::workspace::Page::Preview, w, cx)
    })?;
    draw(cx, "preview.png")?;
    key(cx, "tab")?;
    key(cx, "tab")?;
    key(cx, "enter")?;
    ensure!(
        handle.read_with(cx, |view, _| view.preview.as_ref().unwrap().state())? == (true, 1),
        "plugin activation failed"
    );
    key(cx, "shift-tab")?;
    key(cx, "enter")?;
    ensure!(
        handle.read_with(cx, |view, _| view.preview.as_ref().unwrap().state())? == (false, 1),
        "revocation failed"
    );
    key(cx, "escape")?;
    ensure!(
        handle.read_with(cx, |view, _| view.preview.is_none())?,
        "preview dismissal failed"
    );
    println!(
        "OK: {count} records, navigation, Chinese query, reset, Tab, plugin activation and revocation"
    );
    Ok(())
}
