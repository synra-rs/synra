//! Force both recovery paths to fail, then let the parent process send WM_CLOSE.
use global_hotkey::GlobalHotKeyManager;

use super::*;

pub fn prepare() -> Result<Option<GlobalHotKeyManager>> {
    crate::smoke_exit().then(occupy_shortcut).transpose()
}

pub fn tray(entries: &Integrations) -> Result<()> {
    ensure!(!crate::smoke_exit(), "模拟托盘故障");
    entries.rebuild()
}

fn occupy_shortcut() -> Result<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new()?;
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
    recovery::exercise(first, true, cx).await?;
    println!("READY: close fallback");
    std::io::stdout().flush()?;
    until(cx, "OS close request", |_| Ok(desktop.signals.stopping())).await?;
    println!("OK: OS close with no tray and occupied shortcut");
    Ok(())
}

pub fn delay() {
    if crate::smoke_exit() {
        std::thread::sleep(Duration::from_millis(350));
    }
}

pub async fn verify(stop: gpui::Task<Result<()>>, cx: &AsyncApp) -> Result<()> {
    let started = Instant::now();
    cx.background_executor()
        .timer(Duration::from_millis(50))
        .await;
    ensure!(
        started.elapsed() < Duration::from_millis(350),
        "foreground stalled"
    );
    println!("OK: foreground responsive while stopping");
    stop.await?;
    println!("OK: host stopped before GPUI quit");
    Ok(())
}
