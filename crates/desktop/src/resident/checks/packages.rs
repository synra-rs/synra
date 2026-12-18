//! Exercise pre-window admission, sibling processes and the drop callback
//! against a disposable profile, without installing anything.
use super::*;
use crate::workspace::Page;
use gpui::{ExternalPaths, FileDropEvent, PlatformInput, point, px};
use std::path::PathBuf;
use synra_host::{PluginAction, plugin_fixture};

fn drop_files(
    first: Main,
    paths: impl IntoIterator<Item = PathBuf>,
    cx: &mut AsyncApp,
) -> Result<()> {
    let position = point(px(50.), px(50.));
    let paths = ExternalPaths(paths.into_iter().collect());
    AnyWindowHandle::from(first).update(cx, |_, w, cx| {
        w.draw(cx).clear(cx);
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Pending { position },
            FileDropEvent::Submit { position },
            FileDropEvent::Ended,
        ] {
            w.dispatch_event(PlatformInput::FileDrop(event), cx);
        }
    })?;
    Ok(())
}

pub(super) async fn exercise(
    first: Main,
    profile: PathBuf,
    slot: &HostSlot,
    cx: &mut AsyncApp,
) -> Result<()> {
    let host = slot.get().unwrap();
    let epoch = host.snapshot().epoch;
    let cold = slot.opens.peek().unwrap();
    ensure!(!cold.package.exists());
    ensure!(first.read_with(cx, |v, _| {
        v.open_timer.as_ref().is_some_and(|(id, _)| *id == cold.id)
            && v.page == Page::Home
            && v.plugins.error.is_none()
    })?);
    first.update(cx, |v, w, cx| v.resolve_open(cold.id, false, w, cx))?;
    ensure!(slot.opens.peek().is_none());

    let package = profile.join("审核 示例.synra");
    std::fs::rename(
        plugin_fixture(&profile, "@acme/open", "1.0.0", &[])?,
        &package,
    )?;
    for _ in 0..2 {
        let directory = profile.clone();
        let path = package.clone();
        cx.background_executor()
            .spawn(async move { visibility::wake_process(directory, Some(path)) })
            .await?;
    }
    let open = slot.opens.peek().unwrap();
    ensure!(open.package == package);
    until(cx, "package banner", |cx| {
        first.read_with(cx, |v, _| {
            v.open_timer.as_ref().is_some_and(|(id, _)| *id == open.id)
        })
    })
    .await?;
    first.update(cx, |v, w, cx| v.resolve_open(cold.id, true, w, cx))?;
    ensure!(slot.opens.peek().unwrap().id == open.id);
    ensure!(host.snapshot().plugins.review.is_none());
    ensure!(first.read_with(cx, |v, _| v.page == Page::Home && !v.plugins.busy())?);

    first.update(cx, |v, w, cx| v.resolve_open(open.id, true, w, cx))?;
    ensure!(slot.opens.peek().is_none());
    until(cx, "review after consent", |cx| {
        first.read_with(cx, |v, _| {
            v.page == Page::Plugins
                && !v.plugins.busy()
                && v.live.snapshot.as_ref().unwrap().plugins.review.is_some()
        })
    })
    .await?;
    let snapshot = host.snapshot();
    let review = snapshot.plugins.review.as_ref().unwrap();
    ensure!(review.id.to_string() == "@acme/open" && snapshot.plugins.installed.is_empty());

    drop_files(first, [package, cold.package.clone()], cx)?;
    ensure!(slot.opens.peek().is_none() && first.read_with(cx, |v, _| v.drop_error.is_some())?);
    drop_files(first, [cold.package], cx)?;
    let queued = slot.opens.peek().unwrap();
    first.update(cx, |v, w, cx| v.resolve_open(queued.id, true, w, cx))?;
    ensure!(slot.opens.peek().unwrap().id == queued.id);
    ensure!(host.snapshot().plugins.review.as_ref().unwrap().request == review.request);
    first.update(cx, |v, w, cx| {
        v.resolve_open(queued.id, false, w, cx);
        v.plugin_command(PluginAction::Discard(review.request), cx);
    })?;
    until(cx, "discard package", |cx| {
        first.read_with(cx, |v, _| {
            !v.plugins.busy() && v.live.snapshot.as_ref().unwrap().plugins.review.is_none()
        })
    })
    .await?;
    first.update(cx, |v, w, cx| v.navigate(Page::Home, w, cx))?;
    ensure!(host.snapshot().epoch == epoch && host.snapshot().plugins.installed.is_empty());
    ensure!(slot.opens.peek().is_none());
    println!("OK: package opens, duplicate launches, explicit review, drop guard, discard");
    Ok(())
}
