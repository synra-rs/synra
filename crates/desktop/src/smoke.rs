//! Opt-in native renderer checks. Live tests own both temporary profiles.
mod pairing;
mod plugins;
mod pointer;
mod transfer;
use crate::workspace::Workspace;
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, EntityInputHandler, Keystroke, WindowHandle, px, size};
use std::{path::PathBuf, time::Duration};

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
        && !crate::smoke_exit()
        && let crate::Source::Live(config, slot) = &source
    {
        let path = config.directory.join("冷启动 未读取.synra");
        slot.opens.admit(crate::opening::Open::new(&path)?)?;
    }
    Ok((source, Some(std::sync::Arc::new(dir))))
}

pub async fn run(
    handle: WindowHandle<Workspace>,
    path: PathBuf,
    fixture: Option<&tempfile::TempDir>,
    cx: &mut AsyncApp,
) -> Result<()> {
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
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(10))
            .await;
    }
    std::fs::create_dir_all(&path)?;
    let draw = |cx: &mut AsyncApp, name: &str| -> Result<()> {
        let image = window.update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??;
        ensure!(
            image.width() >= 860 && image.height() >= 600,
            "unexpected render size {:?}",
            image.dimensions()
        );
        ensure!(
            image.pixels().any(|p| p[0] > 160 && p[2] > 160),
            "no foreground pixels"
        );
        image.save(path.join(name))?;
        Ok(())
    };
    let key = |cx: &mut AsyncApp, name: &'static str| -> Result<()> {
        window.update(cx, |_, w, cx| {
            let keystroke = Keystroke::parse(name).unwrap();
            w.dispatch_keystroke(keystroke.clone(), cx);
            w.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                cx,
            );
        })?;
        window.update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
        Ok(())
    };
    if let Some(dir) = fixture {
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
    handle.update(cx, |view, w, cx| {
        view.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, "手机", w, cx)
        });
    })?;
    ensure!(
        handle.read_with(cx, |view, _| view.devices.len() > 0
            && view.devices.len() < count)?,
        "search failed"
    );
    draw(cx, "search.png")?;
    key(cx, "escape")?;
    ensure!(
        handle.read_with(cx, |view, _| view.devices.len() == count)?,
        "clear failed"
    );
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
