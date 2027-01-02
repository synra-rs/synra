//! The lifecycle build routes registration to isolated memory. Hotkey checks
//! use the OS manager and release only keys acquired by this test.
use super::*;
use crate::resident::login::{Report, Status};
use settings::{button, key};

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

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    button(main, "open-system", cx)?;
    status(main, Status::Absent, cx).await?;
    button(main, "login-change", cx)?;
    status(main, Status::Registered, cx).await?;
    language::capture(main, "system-en.png", cx)?;
    key(main, "escape", cx)?;
    ensure!(!main.read_with(cx, |v, _| v.settings.system)?);
    button(main, "open-system", cx)?;
    status(main, Status::Registered, cx).await?;
    button(main, "login-change", cx)?;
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
