//! Exercise both recovery choices using GPUI's real tab order.
use super::*;
use settings::key;
use synra_host::Recovery;

pub(super) async fn exercise(main: Main, safe: bool, cx: &mut AsyncApp) -> Result<()> {
    let (before, after, path) = if safe {
        key(main, "ctrl-3", cx)?;
        ensure!(main.read_with(cx, |v, _| v.page == crate::workspace::Page::Plugins)?);
        (
            Recovery::SafeMode,
            Recovery::ResumeOnRestart,
            "safe-mode.png",
        )
    } else {
        (
            Recovery::Interrupted { count: 1 },
            Recovery::Clean,
            "recovery.png",
        )
    };
    ensure!(main.read_with(cx, |v, _| v.live.recovery)? == before);
    until(cx, "non-minimized recovery window", |cx| {
        main.update(cx, |_, w, _| w.viewport_size().width > gpui::px(600.))
    })
    .await?;
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    let frame = AnyWindowHandle::from(main).update(cx, |_, w, cx| {
        w.draw(cx).clear(cx);
        w.render_to_image()
    })??;
    ensure!(frame.width() > 600 && frame.height() > 360);
    frame.save(std::path::Path::new(&directory).join(path))?;
    if safe {
        key(main, "tab", cx)?;
        ensure!(main.update(cx, |v, w, _| v.settings_focus.is_focused(w))?);
    }
    key(main, "tab", cx)?;
    key(main, "enter", cx)?;
    until(cx, "acknowledge previous exit", |cx| {
        main.read_with(cx, |v, _| {
            v.live.recovery == after && v.live.recovery.plugins_paused() == safe
        })
    })
    .await?;
    println!("OK: desktop interruption notice and keyboard acknowledgement, safe={safe}");
    Ok(())
}
