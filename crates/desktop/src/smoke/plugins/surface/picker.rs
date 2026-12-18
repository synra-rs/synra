//! Optional real dialogs. The Windows test driver operates only this process.
use super::*;
use std::{path::PathBuf, time::Duration};

pub(super) fn enabled() -> bool {
    cfg!(windows) && std::env::var_os("SYNRA_SMOKE_NATIVE_PICKER").as_deref() == Some("1".as_ref())
}

pub(super) fn output() -> Result<PathBuf> {
    std::env::var_os("SYNRA_SMOKE_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("missing isolated picker directory"))
}

pub(super) async fn dismissals(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    for expire in [false, true] {
        let started = std::time::Instant::now();
        let old = view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            if expire {
                // Shorten only this picker wait. Never extend a host grant.
                v.plugins.smoke_picker_limit = Some(Duration::from_secs(4));
            }
            v.plugins
                .surface
                .as_ref()
                .and_then(|p| p.session())
                .and_then(|s| s.activation(6))
                .ok_or_else(|| anyhow::anyhow!("no active file control before expiry={expire}"))
        })??;
        click(cx, 4)?;
        until(view, cx, "waiting for native file picker", |v| {
            !v.plugins.busy()
        })
        .await?;
        // GPUI drops the receiver before the OS modal loop has unwound.
        // Only reactivate this hidden window after the driver saw it close.
        let done = output()?.join(if expire { "expire.done" } else { "cancel.done" });
        until(view, cx, "picker still visible", |_| done.is_file()).await?;
        view.update(cx, |v, _, cx| {
            ensure!(v.plugins.file.is_none(), "unexpected file confirmation");
            ensure!(!v.guest.as_ref().unwrap().picking, "picker still active");
            let page = v.plugins.surface.as_ref().unwrap();
            ensure!(
                !page.session().unwrap().accepts(&old),
                "old click still accepted"
            );
            if expire {
                ensure!(
                    started.elapsed() >= Duration::from_secs(4),
                    "picker ended before expiry"
                );
            }
            if expire && !page.suspended() {
                let message = v.plugins.error.as_deref().unwrap_or_default();
                ensure!(
                    message.contains("已过期") || message.contains("expired"),
                    "expiry: {message}"
                );
                v.refresh_surface(cx);
            }
            // A hidden smoke window never receives foreground activation
            // from Windows after a modal loop. Deliver that notification here.
            v.guest_activity(true, cx);
            Ok::<_, anyhow::Error>(())
        })??;
        ready(view, cx, "refresh after picker dismissal", |_| true).await?;
        gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    }
    println!("OK: Windows picker cancelled and expired without replay");
    Ok(())
}

pub(super) async fn close_during_pick(
    main: WindowHandle<Workspace>,
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    view.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    click(cx, 4)?;
    // Close only after the test driver has seen a real OS dialog.
    let seen = output()?.join("close.seen");
    until(view, cx, "picker before closing guest", |v| {
        v.guest.as_ref().is_some_and(|guest| guest.picking) && seen.is_file()
    })
    .await?;
    view.update(cx, |v, w, cx| v.close_guest(w, cx))?;
    let closed = output()?.join("close.done");
    until(main, cx, "OS picker remained after closing guest", |_| {
        closed.is_file()
    })
    .await?;
    println!("OK: closed guest with native picker open");
    Ok(())
}
