//! Opt-in, process-isolated exercise of the Windows event loop and the real host.
pub(super) mod exit;
mod incoming;
mod installed;
mod language;
mod packages;
mod publishers;
mod recovery;
mod retention;
mod search;
mod settings;
mod system;
mod theme;
mod updates;
mod visibility;

use std::time::{Duration, Instant};

use anyhow::{bail, ensure};
use gpui::{AnyWindowHandle, QuitMode};

use super::*;

pub(super) fn start(
    desktop: &Rc<Desktop>,
    current: &Rc<Cell<Main>>,
    source: &Source,
    cx: &mut AsyncApp,
) -> gpui::Task<Result<()>> {
    let desktop = desktop.clone();
    let current = current.clone();
    let source = source.clone();
    cx.spawn(async move |cx| {
        let result = if crate::smoke_exit() {
            exit::close_request(&desktop, current.get(), cx).await
        } else {
            run(&desktop, &current, source, cx).await
        };
        desktop.signals.quit();
        result
    })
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

async fn run(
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
    packages::exercise(first, config.directory.clone(), &slot, cx).await?;
    settings::exercise(first, &slot, cx).await?;
    system::shortcut(desktop, first, cx)?;
    visibility::exercise(desktop, first, config.directory, &slot, cx).await?;
    incoming::exercise(first, slot, cx).await?;
    if tray {
        desktop.entries.rebuild()?;
    } else {
        cx.update(|cx| cx.set_quit_mode(QuitMode::Explicit));
    }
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
        ensure!(restored.read_with(cx, |v, _| { !v.controls.as_ref().unwrap().tray })?);
    }
    ensure!(!desktop.resident.get() && restored.update(cx, |_, w, _| native::visible(w))??);
    AnyWindowHandle::from(restored).update(cx, |_, w, cx| desktop.close(w, cx))?;
    ensure!(desktop.signals.stopping());
    println!(
        "OK: second launch, 50 cycles, plugin, same host, last window, close fallback, tray={tray}, hotkey={}",
        desktop.entries.shortcut_enabled()
    );
    Ok(())
}
