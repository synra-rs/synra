//! Exercise trusted audit controls on the disposable workspace's real test guest.
use super::*;

type View = WindowHandle<Workspace>;

async fn loaded(view: View, cx: &mut AsyncApp) -> Result<()> {
    until(view, cx, "activity read", |v| {
        v.plugins
            .inspection
            .as_ref()
            .is_some_and(|panel| panel.pending.is_none())
    })
    .await?;
    ensure!(
        view.read_with(cx, |v, _| {
            let panel = v.plugins.inspection.as_ref().unwrap();
            panel.report.is_some()
        })?,
        "activity unavailable"
    );
    Ok(())
}

pub(super) async fn check(
    view: View,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    more(view, cx, click, 1)?;
    loaded(view, cx).await?;
    draw(cx, "plugin-activity.png")?;
    let more = view.read_with(cx, |v, _| {
        let report = v
            .plugins
            .inspection
            .as_ref()
            .unwrap()
            .report
            .as_ref()
            .unwrap();
        ensure!(!report.rows.is_empty() && !report.incomplete);
        ensure!(report.quota.is_some());
        Ok::<_, anyhow::Error>(report.more)
    })??;
    if more {
        click(cx, 3)?;
        loaded(view, cx).await?;
        ensure!(view.read_with(cx, |v, _| {
            v.plugins
                .inspection
                .as_ref()
                .unwrap()
                .report
                .as_ref()
                .unwrap()
                .page
                == 1
        })?);
    }
    click(cx, 2)?;
    loaded(view, cx).await?;
    let clear = view.read_with(cx, |v, _| {
        let report = v
            .plugins
            .inspection
            .as_ref()
            .unwrap()
            .report
            .as_ref()
            .unwrap();
        if report.more { 4 } else { 3 }
    })?;
    click(cx, clear)?;
    ensure!(view.read_with(cx, |v, _| v.plugins.inspection.as_ref().unwrap().confirm)?);
    draw(cx, "plugin-audit-confirm.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| {
        let panel = v.plugins.inspection.as_ref().unwrap();
        !panel.confirm && !panel.report.as_ref().unwrap().rows.is_empty()
    })?);
    click(cx, clear)?;
    click(cx, 1)?;
    ensure!(view.read_with(cx, |v, _| !v.plugins.inspection.as_ref().unwrap().confirm)?);
    click(cx, clear)?;
    click(cx, 2)?;
    loaded(view, cx).await?;
    ensure!(view.read_with(cx, |v, _| {
        v.plugins
            .inspection
            .as_ref()
            .unwrap()
            .report
            .as_ref()
            .unwrap()
            .rows
            .is_empty()
    })?);
    draw(cx, "plugin-audit-cleared.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.inspection.is_none())?);
    println!("OK: guest audit, current limits, refresh, cancel, explicit clearing and back");
    Ok(())
}
