//! Exercise pre-window admission, sibling processes and the drop callback
//! against a disposable profile, without installing anything.
use super::*;
use crate::{opening::Target, workspace::Page};
use anyhow::Context as _;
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
    let Target::Package(cold_path) = cold.target else {
        bail!("expected a package")
    };
    ensure!(!cold_path.exists());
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
    ensure!(open.target == Target::Package(package.clone()));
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

    shares(first, &profile, slot, cx).await?;
    ensure!(host.snapshot().plugins.review.as_ref().unwrap().request == review.request);
    drop_files(first, [package, cold_path.clone()], cx)?;
    ensure!(slot.opens.peek().is_none() && first.read_with(cx, |v, _| v.drop_error.is_some())?);
    drop_files(first, [cold_path], cx)?;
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

async fn shares(
    first: Main,
    profile: &std::path::Path,
    slot: &HostSlot,
    cx: &mut AsyncApp,
) -> Result<()> {
    for link in [
        "synra://share?text=%E4%BD%A0%E5%A5%BD+Synra%0AC%3A%5Ctest.synra",
        "synra://share?text=你好+Synra%0AC%3A%5Ctest.synra",
        "synra://unknown?text=private",
        "synra://share?url=https%3A%2F%2Fexample.test%2Fdemo",
    ] {
        let directory = profile.to_owned();
        cx.background_executor()
            .spawn(async move { visibility::wake_process(directory, Some(link.into())) })
            .await?;
    }
    let device = synra_host::DeviceId::new();
    let link = crate::opening::device_link(device);
    let directory = profile.to_owned();
    cx.background_executor()
        .spawn(async move { visibility::wake_process(directory, Some(link.into())) })
        .await?;
    let id = slot.opens.peek().unwrap().id;
    until(cx, "share banner", |cx| {
        first.read_with(cx, |v, _| {
            v.open_timer.as_ref().is_some_and(|(key, _)| *key == id)
        })
    })
    .await?;
    ensure!(
        first
            .update(cx, |v, _, cx| v.take_visible_share(id, cx))?
            .is_none()
    );
    first.update(cx, |v, _, cx| v.toggle_share(id, cx))?;
    language::capture(first, "share-review.png", cx)?;
    first.update(cx, |v, _, cx| v.toggle_share(id, cx))?;
    ensure!(
        first
            .update(cx, |v, _, cx| v.take_visible_share(id, cx))?
            .is_none()
    );
    // Exercise the exact copy payload without changing the user's clipboard.
    let text = first.update(cx, |v, _, cx| {
        v.toggle_share(id, cx);
        v.take_visible_share(id, cx)
    })?;
    ensure!(text.as_deref() == Some("你好 Synra\nC:\\test.synra"));
    let unknown = slot.opens.peek().unwrap();
    ensure!(unknown.target == Target::UnknownLink);
    first.update(cx, |v, w, cx| v.resolve_open(unknown.id, false, w, cx))?;
    let last = slot.opens.peek().unwrap();
    ensure!(last.target == Target::Share("https://example.test/demo".into()));
    first.update(cx, |v, w, cx| {
        v.toggle_share(id, cx);
        v.resolve_open(id, false, w, cx);
    })?;
    ensure!(first.read_with(cx, |v, _| v.expanded_share.is_none()
        && v.page == Page::Plugins)?);
    ensure!(slot.opens.peek().unwrap().id == last.id);
    first.update(cx, |v, w, cx| v.resolve_open(last.id, false, w, cx))?;
    let queued = slot.opens.peek().context("missing device link")?;
    ensure!(queued.target == Target::Device(device));
    language::capture(first, "device-link.png", cx)?;
    let snapshot = slot.get().unwrap().snapshot();
    ensure!(snapshot.scan.is_none() && snapshot.pairing.is_none());
    ensure!(first.read_with(cx, |v, _| v.page == Page::Plugins)?);
    first.update(cx, |v, w, cx| v.resolve_open(queued.id, false, w, cx))?;
    ensure!(slot.opens.peek().is_none());
    println!("OK: device link queued during package review without navigation or scan");
    println!("OK: shared text, duplicate links, unknown link, private preview, stale dismissal");
    Ok(())
}
