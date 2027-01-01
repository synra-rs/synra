//! Real GPUI list and real loopback host in the lifecycle process only.
mod measure;
use super::*;
use crate::{Workspace, live::HostSlot};
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, EntityInputHandler, PlatformInput, ScrollDelta, ScrollEvent,
    WindowHandle, point,
};
use std::sync::Arc;
use synra_host::{
    PluginAction,
    diagnostics::{CAPACITY, Event},
};

type Main = WindowHandle<Workspace>;

async fn scans(slot: &Arc<HostSlot>, count: usize, cx: &mut AsyncApp) -> Result<u64> {
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let host = owner.get().unwrap();
            for _ in 0..count {
                host.scan()?;
            }
            Ok(host.diagnostics().after(0).last().unwrap().id)
        })
        .await
}

fn draw(main: Main, cx: &mut AsyncApp) -> Result<()> {
    AnyWindowHandle::from(main).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    Ok(())
}

fn query(main: Main, panel: &Entity<Diagnostics>, text: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |_, w, cx| {
        panel.read(cx).search.clone().update(cx, |field, cx| {
            field.replace_text_in_range(Some(0..4096), text, w, cx);
        });
    })?;
    Ok(())
}

pub(crate) async fn exercise(main: Main, slot: &Arc<HostSlot>, cx: &mut AsyncApp) -> Result<()> {
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let missing = std::env::temp_dir().join("private-log-test-missing.synra");
            ensure!(
                owner
                    .get()
                    .unwrap()
                    .manage_plugin(PluginAction::Review(missing))
                    .is_err()
            );
            Ok::<_, anyhow::Error>(())
        })
        .await?;
    let panel = main.update(cx, |view, w, cx| {
        view.open_diagnostics(w, cx);
        view.settings.diagnostics.clone().unwrap()
    })?;
    draw(main, cx)?;
    panel.update(cx, |p, cx| p.refilter(Some(Level::Error), cx));
    query(main, &panel, "插件管理", cx)?;
    panel.update(cx, |p, cx| {
        ensure!(p.rows.visible.len() == 1 && p.rows.visible[0].event == Event::PluginFailed);
        let output = export::render(p.rows.language, p.rows.visible.iter());
        ensure!(!output.contains("private-log") && output.lines().count() == 1);
        p.expand(p.rows.visible[0].id, cx);
        Ok::<_, anyhow::Error>(())
    })?;
    draw(main, cx)?;
    query(main, &panel, "", cx)?;
    panel.update(cx, |p, cx| {
        p.refilter(None, cx);
        p.follow(cx);
        p.expand(p.rows.cursor(), cx);
    });
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    AnyWindowHandle::from(main)
        .update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??
        .save(std::path::Path::new(&directory).join("diagnostics.png"))?;
    panel.update(cx, |p, cx| p.follow(cx));
    main.update(cx, |view, _, cx| view.show_diagnostics(false, cx))?;
    let hidden = scans(slot, 60, cx).await?;
    ensure!(panel.read_with(cx, |p, _| p.refresh.is_none() && p.rows.cursor() < hidden));
    main.update(cx, |view, _, cx| view.show_diagnostics(true, cx))?;
    ensure!(panel.read_with(cx, |p, _| p.rows.cursor() == hidden));
    measure::sample(main, &panel, slot, cx).await?;
    let target = scans(slot, CAPACITY, cx).await?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while panel.read_with(cx, |p, _| p.rows.cursor()) < target {
        ensure!(std::time::Instant::now() < deadline, "no diagnostic wakeup");
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
    draw(main, cx)?;
    measure::sample(main, &panel, slot, cx).await?;
    let list = panel.read_with(cx, |p, _| p.list.clone());
    ensure!(list.item_count() == CAPACITY && list.bounds_for_item(CAPACITY - 1).is_some());
    AnyWindowHandle::from(main).update(cx, |_, w, cx| {
        w.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position: list.viewport_bounds().center(),
                delta: ScrollDelta::Pixels(point(px(0.), px(180.))),
                ..Default::default()
            }),
            cx,
        );
    })?;
    draw(main, cx)?;
    let top = list.logical_scroll_top();
    ensure!(top.item_ix > 1 && top.item_ix < CAPACITY - 1);
    panel.update(cx, |p, cx| {
        ensure!(!p.following, "scroll did not stop following");
        p.expand(p.rows.visible[top.item_ix + 1].id, cx);
        Ok::<_, anyhow::Error>(())
    })?;
    draw(main, cx)?;
    let anchor = list.logical_scroll_top();
    scans(slot, 2, cx).await?;
    panel.update(cx, Diagnostics::sync);
    draw(main, cx)?;
    let after = list.logical_scroll_top();
    ensure!(
        after.item_ix + 2 == anchor.item_ix && after.offset_in_item == anchor.offset_in_item,
        "anchor changed {anchor:?} -> {after:?}"
    );
    panel.update(cx, Diagnostics::toggle_pause);
    let end = scans(slot, CAPACITY + 10, cx).await?;
    panel.update(cx, |p, cx| {
        p.sync(cx);
        ensure!(p.rows.cursor() < end);
        p.toggle_pause(cx);
        ensure!(p.rows.cursor() == end && p.lost_anchor && p.expanded.is_none());
        ensure!(p.rows.visible.len() == CAPACITY);
        p.follow(cx);
        Ok::<_, anyhow::Error>(())
    })?;
    draw(main, cx)?;
    ensure!(list.bounds_for_item(CAPACITY - 1).is_some());
    println!(
        "OK: diagnostics, search, level, export text, scroll, anchor, pause, eviction and tail"
    );
    Ok(())
}
