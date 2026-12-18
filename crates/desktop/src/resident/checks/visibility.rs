//! Check repeated host-window visibility changes while a plugin window remains open.
use std::{path::PathBuf, process::Command};

use gpui::{Context, Render, Window, div};
use winsafe::{HPROCESS, co::GR};

use super::*;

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

pub(super) fn wake_process(directory: PathBuf, package: Option<PathBuf>) -> Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--profile")
        .arg(directory)
        .args(package)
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

pub(super) async fn exercise(
    desktop: &Desktop,
    first: Main,
    profile: PathBuf,
    slot: &HostSlot,
    cx: &mut AsyncApp,
) -> Result<()> {
    let epoch = slot.get().unwrap().snapshot().epoch;
    let tray = desktop.resident.get();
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
            let directory = profile.clone();
            cx.background_executor()
                .spawn(async move { wake_process(directory, None) })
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
            first.update(cx, |view, w, cx| {
                native::hide(w)?;
                view.set_host_visible(false, cx);
                Ok::<_, anyhow::Error>(())
            })??;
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
    plugin.update(cx, |_, window, _| window.remove_window())?;
    Ok(())
}
