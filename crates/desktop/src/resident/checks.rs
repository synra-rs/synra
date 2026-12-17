//! Opt-in, process-isolated exercise of the Windows event loop and the real host.
use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use anyhow::{bail, ensure};
use gpui::{AnyWindowHandle, Context, Render, div};
use winsafe::{HPROCESS, co::GR};

use super::*;

pub(super) fn occupy_shortcut() -> Result<global_hotkey::GlobalHotKeyManager> {
    let manager = global_hotkey::GlobalHotKeyManager::new()?;
    // The key may already belong to another process. Leave that registration alone.
    let _ = manager.register(integrations::shortcut());
    Ok(manager)
}

pub(super) async fn close_request(desktop: &Desktop, first: Main, cx: &mut AsyncApp) -> Result<()> {
    use std::io::Write;
    ensure!(!desktop.resident.get() && !desktop.entries.shortcut_enabled());
    first.update(cx, |_, w, _| native::show(w, false))??;
    until(cx, "visible fallback", |cx| {
        first.update(cx, |v, w, _| {
            Ok(v.live.snapshot.is_some() && v.controls.is_some() && native::visible(w)?)
        })?
    })
    .await?;
    println!("READY: close fallback");
    std::io::stdout().flush()?;
    until(cx, "OS close request", |_| {
        Ok(desktop.signals.0.is_closed())
    })
    .await?;
    println!("OK: OS close with no tray and occupied shortcut");
    Ok(())
}

struct PluginWindow;

impl Render for PluginWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("Synra · 插件窗口测试")
    }
}

fn counts() -> Result<[u32; 3]> {
    let process = HPROCESS::GetCurrentProcess();
    Ok([
        process.GetProcessHandleCount()?,
        process.GetGuiResources(GR::USEROBJECTS)?,
        process.GetGuiResources(GR::GDIOBJECTS)?,
    ])
}

async fn until(
    cx: &mut AsyncApp,
    label: &str,
    mut ready: impl FnMut(&mut AsyncApp) -> Result<bool>,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready(cx)? {
        ensure!(Instant::now() < deadline, "timeout: {label}");
        cx.background_executor()
            .timer(Duration::from_millis(15))
            .await;
    }
    Ok(())
}

fn wake_process(directory: PathBuf) -> Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--profile")
        .arg(directory)
        .env_remove("SYNRA_SMOKE_DIR")
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "wake returned {status}");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    child.wait()?;
    bail!("second launch started another application");
}

pub(super) async fn run(
    desktop: &Desktop,
    current: &Cell<Main>,
    source: Source,
    cx: &mut AsyncApp,
) -> Result<()> {
    let Source::Live(config, slot) = source else {
        bail!("live host required")
    };
    let tray = desktop.resident.get();
    if !tray {
        println!(
            "SKIP: Explorer tray unavailable (shell visible={})",
            winsafe::HWND::GetShellWindow().is_some()
        );
    }
    let first = current.get();
    until(cx, "initial snapshot", |cx| {
        first.read_with(cx, |v, _| v.live.snapshot.is_some())
    })
    .await?;
    let epoch = slot.get().unwrap().snapshot().epoch;
    let options = cx.update(|cx| crate::settings(true, cx));
    let plugin = cx
        .open_window(options, |_, cx| cx.new(|_| PluginWindow))
        .await?;
    plugin.update(cx, |_, w, _| native::show(w, false))??;
    until(cx, "plugin shown", |cx| {
        plugin.update(cx, |_, w, _| native::visible(w))?
    })
    .await?;
    let mut baseline = None;
    for pass in 1..=50 {
        if pass == 1 {
            let directory = config.directory.clone();
            cx.background_executor()
                .spawn(async move { wake_process(directory) })
                .await?;
        } else {
            for _ in 0..100 {
                desktop.signals.show();
            }
        }
        until(cx, "show", |cx| {
            first.update(cx, |_, w, _| native::visible(w))?
        })
        .await?;
        if tray {
            AnyWindowHandle::from(first).update(cx, |_, w, cx| desktop.close(w, cx))?;
        } else {
            // Exercise the real HWND and named event separately. A normal
            // close without an accessible tray must always initiate shutdown.
            first.update(cx, |_, w, _| native::hide(w))??;
        }
        until(cx, "hide", |cx| {
            Ok(!first.update(cx, |_, w, _| native::visible(w))??)
        })
        .await?;
        ensure!(plugin.update(cx, |_, w, _| native::visible(w))??);
        ensure!(cx.update(|cx| cx.windows().len()) == 2);
        ensure!(slot.get().unwrap().snapshot().epoch == epoch);
        if matches!(pass, 10 | 30 | 50) {
            let sample = counts()?;
            let start = *baseline.get_or_insert(sample);
            println!("pass {pass} handles/user/gdi: {sample:?}");
            ensure!(
                sample[0] <= start[0] + 16
                    && sample[1] <= start[1] + 2
                    && sample[2] <= start[2] + 2
            );
        }
    }
    if tray {
        desktop.entries.rebuild()?;
    } else {
        cx.update(|cx| cx.set_quit_mode(QuitMode::Explicit));
    }
    plugin.update(cx, |_, window, _| window.remove_window())?;
    first.update(cx, |_, window, _| window.remove_window())?;
    until(cx, "last window destroyed", |cx| {
        Ok(cx.update(|cx| cx.windows().is_empty()))
    })
    .await?;
    desktop.signals.show();
    until(cx, "main recreated", |cx| {
        Ok(current.get().window_id() != first.window_id()
            && cx.update(|cx| cx.windows().len() == 1))
    })
    .await?;
    let restored = current.get();
    ensure!(restored.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().epoch)? == epoch);
    desktop.signals.show();
    until(cx, "restored", |cx| {
        restored.update(cx, |_, w, _| native::visible(w))?
    })
    .await?;
    if tray {
        desktop.entries.clear();
        AnyWindowHandle::from(restored).update(cx, |_, w, cx| desktop.close(w, cx))?;
    } else {
        cx.update(|cx| desktop.set_mode(false, cx));
        ensure!(restored.read_with(cx, |v, _| {
            v.controls.as_ref().unwrap().hint.contains("不可用")
        })?);
    }
    ensure!(!desktop.resident.get() && restored.update(cx, |_, w, _| native::visible(w))??);
    AnyWindowHandle::from(restored).update(cx, |_, w, cx| desktop.close(w, cx))?;
    ensure!(desktop.signals.0.is_closed());
    println!(
        "OK: second launch, 50 cycles, plugin, same host, last window, close fallback, tray={tray}, hotkey={}",
        desktop.entries.shortcut_enabled()
    );
    Ok(())
}
