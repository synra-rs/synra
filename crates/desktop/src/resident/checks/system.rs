//! The lifecycle build routes registration to isolated memory. Hotkey checks
//! use the OS manager and release only keys acquired by this test.
use super::*;
use crate::resident::login::{Report, Status};
use settings::key;

async fn status(main: Main, expected: Status, cx: &mut AsyncApp) -> Result<()> {
    until(cx, "sign-in status", |cx| {
        main.read_with(cx, |v, _| {
            v.settings.system
                && v.system.report
                    == Some(Report {
                        status: expected,
                        failed: false,
                    })
        })
    })
    .await
}

fn activate(main: Main, tabs: usize, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    for _ in 0..tabs {
        key(main, "tab", cx)?;
    }
    key(main, "enter", cx)
}

async fn toggle_alerts(main: Main, enabled: bool, cx: &mut AsyncApp) -> Result<()> {
    // Back, sign-in toggle, refresh, Windows settings, receipt alerts.
    activate(main, 5, cx)?;
    until(cx, "receipt alert setting", |cx| {
        main.read_with(cx, |v, _| {
            !v.system.receipts.saving()
                && !v.system.receipts.save_failed
                && v.live.snapshot.as_ref().unwrap().notify_on_receive() == enabled
        })
    })
    .await
}

pub(super) async fn enable_alerts(main: Main, cx: &mut AsyncApp) -> Result<()> {
    key(main, "ctrl-4", cx)?;
    activate(main, 1, cx)?;
    status(main, Status::Absent, cx).await?;
    toggle_alerts(main, true, cx).await?;
    language::capture(main, "system-alerts.png", cx)?;
    key(main, "escape", cx)
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    activate(main, 1, cx)?;
    status(main, Status::Absent, cx).await?;
    activate(main, 2, cx)?;
    status(main, Status::Registered, cx).await?;
    language::capture(main, "system-en.png", cx)?;
    toggle_alerts(main, false, cx).await?;
    key(main, "escape", cx)?;
    ensure!(!main.read_with(cx, |v, _| v.settings.system)?);
    activate(main, 1, cx)?;
    status(main, Status::Registered, cx).await?;
    activate(main, 2, cx)?;
    status(main, Status::Absent, cx).await?;
    key(main, "escape", cx)?;
    ensure!(!main.read_with(cx, |v, _| v.settings.system)?);
    println!("OK: sign-in settings, keyboard register, reopen, remove and escape in memory");
    Ok(())
}

pub(super) fn shortcut(desktop: &Desktop, main: Main, cx: &mut AsyncApp) -> Result<()> {
    let Some(manager) = &desktop.conflict else {
        println!("SKIP: shortcut occupied outside test");
        return Ok(());
    };
    let retry = |cx: &mut AsyncApp| {
        main.update(cx, |v, _, cx| {
            v.retry_shortcut(cx);
            v.controls.as_ref().unwrap().shortcut
        })
    };
    ensure!(!retry(cx)? && !desktop.entries.shortcut_enabled());
    manager.unregister(integrations::shortcut())?;
    ensure!(retry(cx)? && desktop.entries.shortcut_enabled());
    ensure!(retry(cx)?);
    println!("OK: hotkey conflict, retry after release and idempotent registration");
    Ok(())
}
