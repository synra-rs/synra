//! Exercise the actual consent UI and dedicated TCP link with a recorder only.
use super::{Workspace, pairing::until};
use anyhow::{Context, Result, ensure};
use gpui::{AsyncApp, WindowHandle};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use synra_host::{Host, PluginAction::*, PluginCard, PointerEvent, PointerPhase, plugin_fixture};

const ID: &str = "@acme/pointer-check";
const CAP: &str = "platform:control-pointer";

fn prepare(host: &Host, folder: &Path) -> Result<PluginCard> {
    let wait = |test: fn(&PluginCard) -> bool| -> Result<PluginCard> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(card) = host
                .snapshot()
                .plugins
                .installed
                .iter()
                .find(|p| p.key.id.as_str() == ID && test(p))
            {
                return Ok(card.clone());
            }
            ensure!(Instant::now() < deadline, "pointer fixture did not update");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    host.manage_plugin(Review(plugin_fixture(folder, ID, "1.0.0", &[CAP])?))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let ticket = loop {
        if let Some(review) = &host.snapshot().plugins.review {
            ensure!(review.id.as_str() == ID);
            break review.request;
        }
        ensure!(Instant::now() < deadline, "pointer fixture review");
        std::thread::sleep(Duration::from_millis(10));
    };
    host.manage_plugin(Install(ticket))?;
    host.manage_plugin(Consent(wait(|_| true)?.key, vec![CAP.into()]))?;
    host.manage_plugin(Enable(wait(|p| p.approved)?.key))?;
    wait(|p| p.active)
}

fn phase(v: &Workspace) -> Option<PointerPhase> {
    v.live.snapshot.as_ref()?.pointer.as_ref().map(|p| p.phase)
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    dir: &tempfile::TempDir,
    peer: &Arc<Host>,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("no host")
    };
    let desktop = slot.clone();
    let folder = dir.path().to_owned();
    let (events, active) = cx
        .background_executor()
        .spawn(async move {
            let host = desktop.get().context("no desktop")?;
            Ok::<_, anyhow::Error>((host.record_pointer()?, prepare(host, &folder)?))
        })
        .await?;
    for approve in [false, true] {
        let sender = peer.clone();
        let target = slot.clone();
        let probe = cx
            .background_executor()
            .spawn(async move {
                let host = target.get().context("no desktop")?;
                sender.discover_local(host)?;
                sender.probe_pointer(host, ID)
            })
            .await?;
        until(view, cx, "pointer prompt", |v| {
            phase(v) == Some(PointerPhase::Pending)
        })
        .await?;
        // The simulated sender stays in the foreground throughout review.
        // Poll at interaction boundaries, including CPU-heavy PNG captures.
        probe.status()?;
        draw(cx, "pointer-request.png")?;
        probe.status()?;
        view.update(cx, |v, w, cx| v.home_focus.focus(w, cx))?;
        key(cx, "enter")?;
        ensure!(view.read_with(cx, |v, _| phase(v))? == Some(PointerPhase::Pending));
        let choose =
            |cx: &mut AsyncApp| super::activate(view, cx, &key, if approve { 2 } else { 1 });
        choose(cx)?;
        if approve {
            ensure!(
                view.read_with(cx, |v, _| v.live.pointer_review.is_some())?,
                "review missing"
            );
            ensure!(
                events.try_recv().is_err(),
                "adapter created before approval"
            );
            probe.status()?;
            draw(cx, "pointer-review.png")?;
            probe.status()?;
            choose(cx)?;
            until(view, cx, "pointer active", |v| {
                phase(v) == Some(PointerPhase::Active)
            })
            .await?;
            ensure!(events.try_recv()? == PointerEvent::Created);
            probe.status()?;
            key(cx, "ctrl-2")?;
            draw(cx, "pointer-active.png")?;
            probe.status()?;
            key(cx, "escape")?;
        }
        until(view, cx, "pointer ended", |v| {
            phase(v) == Some(PointerPhase::Ended)
        })
        .await?;
        if approve {
            until(view, cx, "pointer release", |_| {
                events.try_recv() == Ok(PointerEvent::Released)
            })
            .await?;
        }
        let reason = view.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .pointer
                .as_ref()
                .unwrap()
                .reason
                .clone()
        })?;
        ensure!(
            reason.as_deref() == Some(if approve { "stopped" } else { "declined" }),
            "unexpected terminal reason: {reason:?}"
        );
        ensure!(events.try_recv().is_err());
        drop(probe);
    }
    cx.background_executor()
        .spawn(async move {
            let host = slot.get().context("no desktop")?;
            host.manage_plugin(Revoke(active.key))?;
            let end = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(row) = host
                    .snapshot()
                    .plugins
                    .installed
                    .iter()
                    .find(|p| p.key.id.as_str() == ID && !p.approved)
                {
                    return host.manage_plugin(Remove(row.key.clone()));
                }
                ensure!(Instant::now() < end, "pointer revocation timeout");
                std::thread::sleep(Duration::from_millis(10));
            }
        })
        .await?;
    until(view, cx, "pointer removal", |v| {
        v.live
            .snapshot
            .as_ref()
            .unwrap()
            .plugins
            .installed
            .is_empty()
    })
    .await?;
    println!("OK: pointer refusal, review, consent, cross-page stop and release with no OS input");
    Ok(())
}
