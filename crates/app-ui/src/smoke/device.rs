//! Drive device trust controls on two disposable networked profiles.
use super::{Workspace, pairing::until};
use crate::{
    model::Filter,
    workspace::{Page, device::Change},
};
use anyhow::{Context, Result, ensure};
use gpui::{AsyncApp, Focusable, WindowHandle};
use std::sync::Arc;
use synra_host::{Host, Pairing, PairingAction, RequestId};

type View = WindowHandle<Workspace>;

pub(super) async fn scan(
    view: View,
    cx: &mut AsyncApp,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    use synra_host::diagnostics::Event;
    // The always-visible More menu sits between Scan and Search in tab order.
    key(cx, "shift-tab")?;
    key(cx, "shift-tab")?;
    for cancel in [true, false] {
        key(cx, "enter")?;
        until(view, cx, "manual scan started", |v| {
            !v.command_pending() && v.live.snapshot.as_ref().unwrap().scan.is_some()
        })
        .await?;
        let expected = if cancel {
            gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
            key(cx, "enter")?;
            Event::ScanCancelled
        } else {
            Event::ScanFinished
        };
        until(view, cx, "manual scan ended", |v| {
            let s = v.live.snapshot.as_ref().unwrap();
            !v.command_pending() && s.scan.is_none() && s.notice == Some(expected)
        })
        .await?;
        gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    }
    key(cx, "tab")?;
    key(cx, "tab")?;
    ensure!(view.update(cx, |v, w, cx| v.field.focus_handle(cx).is_focused(w))?);
    println!("OK: manual discovery, cancellation, retry and quiet timeout");
    Ok(())
}

fn review(
    view: View,
    change: Change,
    cx: &mut AsyncApp,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<RequestId> {
    view.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
    key(cx, "tab")?;
    ensure!(
        view.update(cx, |v, w, _| v.device_action_focus.is_focused(w))?,
        "missing device action focus"
    );
    key(cx, "enter")?;
    view.update(cx, |v, w, _| {
        let dialog = v
            .live
            .confirm
            .as_ref()
            .context("device confirmation missing")?;
        ensure!(
            dialog.cancel.is_focused(w) && dialog.decision.change() == Some(change),
            "unsafe initial focus"
        );
        Ok(dialog.decision.token)
    })?
}

pub(super) async fn refuse(
    view: View,
    peer: &Arc<Host>,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let id = peer.snapshot().local_id;
    let local = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().local_id)?;
    let mut incoming = None;
    for block in [false, true] {
        let sender = peer.clone();
        cx.background_executor()
            .spawn(async move { sender.pairing(PairingAction::Start(local)) })
            .await?;
        until(view, cx, "incoming request for refusal", |v| {
            matches!(
                v.live.snapshot.as_ref().unwrap().pairing,
                Some(Pairing::Incoming(_))
            )
        })
        .await?;
        incoming = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().pairing.clone())?;
        let capture = if block { "block.png" } else { "decline.png" };
        draw(cx, capture)?;
        ensure!(view.read_with(cx, |v, _| v.live.incoming.is_some())?);
        key(cx, "tab")?;
        key(cx, "tab")?;
        if block {
            key(cx, "tab")?;
        }
        key(cx, "enter")?;
        until(view, cx, "refused without pairing", |v| {
            let s = v.live.snapshot.as_ref().unwrap();
            !v.command_pending()
                && s.pairing.is_none()
                && peer.snapshot().pairing.is_none()
                && s.devices
                    .iter()
                    .any(|d| d.device_id == id && !d.paired && d.blocked == block)
        })
        .await?;
    }
    view.update(cx, |v, _, cx| {
        v.devices.set_filter(Filter::Blocked);
        cx.notify();
    })?;
    draw(cx, "blocked.png")?;
    let interrupted = review(view, Change::Unblock, cx, key)?;
    // Replay a captured invitation only in this view, in the same update as a late click.
    view.update(cx, |v, w, cx| {
        let snapshot = v.live.snapshot.clone();
        Arc::make_mut(v.live.snapshot.as_mut().unwrap()).pairing = incoming;
        v.field.focus_handle(cx).focus(w, cx);
        v.follow_device_focus(w, cx);
        v.decide_device(interrupted, true, w, cx);
        ensure!(v.live.confirm.is_none() && v.field.focus_handle(cx).is_focused(w));
        ensure!(!v.command_pending());
        v.live.snapshot = snapshot;
        Ok::<_, anyhow::Error>(())
    })??;
    let old = review(view, Change::Unblock, cx, key)?;
    draw(cx, "unblock.png")?;
    key(cx, "enter")?;
    ensure!(
        view.update(cx, |v, w, _| v.live.confirm.is_none()
            && v.list_focus.is_focused(w)
            && v.devices.current().is_some_and(|d| d.blocked))?,
        "default Enter should cancel"
    );
    review(view, Change::Unblock, cx, key)?;
    view.update(cx, |v, w, cx| v.decide_device(old, true, w, cx))?;
    key(cx, "shift-tab")?;
    key(cx, "ctrl-1")?;
    key(cx, "ctrl-k")?;
    key(cx, "down")?;
    ensure!(
        view.update(cx, |v, w, _| v
            .live
            .confirm
            .as_ref()
            .is_some_and(|d| d.apply.is_focused(w))
            && v.page == Page::Devices
            && v.palette.is_none()
            && v.devices.is_selected(id))?,
        "confirmation lost focus"
    );
    key(cx, "tab")?;
    ensure!(view.update(cx, |v, w, _| {
        v.live.confirm.as_ref().unwrap().cancel.is_focused(w)
    })?);
    key(cx, "tab")?;
    key(cx, "enter")?;
    until(view, cx, "unblocked without pairing", |v| {
        !v.command_pending()
            && v.live.confirm.is_none()
            && v.devices.is_empty()
            && v.live
                .snapshot
                .as_ref()
                .unwrap()
                .devices
                .iter()
                .all(|d| !d.blocked && !d.paired)
    })
    .await?;
    draw(cx, "unblocked.png")?;
    ensure!(
        view.update(cx, |v, w, cx| v.field.focus_handle(cx).is_focused(w))?,
        "empty filtered list lost focus"
    );
    view.update(cx, |v, _, cx| {
        v.devices.set_filter(Filter::Nearby);
        cx.notify();
    })?;
    ensure!(
        view.read_with(cx, |v, _| v.devices.is_selected(id))?,
        "unblocked peer not nearby"
    );
    println!("OK: decline, block, default cancel, stale dialog, focus loop and unblock");
    Ok(())
}

pub(super) async fn reconnect(
    view: View,
    peer: &Arc<Host>,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let id = peer.snapshot().local_id;
    let local = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().local_id)?;
    until(view, cx, "idle paired host", |v| !v.command_pending()).await?;
    review(view, Change::Forget, cx, key)?;
    draw(cx, "forget.png")?;
    key(cx, "tab")?;
    key(cx, "escape")?;
    ensure!(view.update(cx, |v, w, _| v.live.confirm.is_none()
        && v.list_focus.is_focused(w)
        && v.devices.current().is_some_and(|d| d.paired))?);
    review(view, Change::Forget, cx, key)?;
    key(cx, "tab")?;
    key(cx, "enter")?;
    until(view, cx, "pairing removed on both devices", |v| {
        !v.command_pending()
            && v.live.snapshot.as_ref().unwrap().paired_count == 0
            && peer.snapshot().paired_count == 0
    })
    .await?;
    let other = peer.clone();
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        unreachable!()
    };
    cx.background_executor()
        .spawn(async move { slot.get().unwrap().discover_local(&other) })
        .await?;
    until(view, cx, "both hosts ready to pair again", |v| {
        peer.snapshot().paired_count == 0
            && v.live.snapshot.as_ref().unwrap().nearby.contains(&id)
            && v.devices.index_of(id).is_some()
    })
    .await?;
    view.update(cx, |v, w, cx| {
        v.devices.select(id);
        v.list_focus.focus(w, cx);
        cx.notify();
    })?;
    draw(cx, "unpaired.png")?;
    for cancel in [true, false] {
        view.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
        key(cx, "tab")?;
        key(cx, "enter")?;
        until(view, cx, "local outgoing request", |v| {
            matches!(
                v.live.snapshot.as_ref().unwrap().pairing,
                Some(Pairing::Outgoing(_))
            ) && matches!(peer.snapshot().pairing, Some(Pairing::Incoming(_)))
        })
        .await?;
        if cancel {
            draw(cx, "cancel-offer.png")?;
            key(cx, "tab")?;
            key(cx, "enter")?;
            until(view, cx, "request withdrawn on both devices", |v| {
                let snapshot = v.live.snapshot.as_ref().unwrap();
                !v.command_pending()
                    && snapshot.pairing.is_none()
                    && peer.snapshot().pairing.is_none()
                    && snapshot.paired_count == 0
                    && peer.snapshot().paired_count == 0
            })
            .await?;
            draw(cx, "offer-withdrawn.png")?;
        }
    }
    draw(cx, "outgoing.png")?;
    let Some(Pairing::Incoming(ask)) = peer.snapshot().pairing.clone() else {
        unreachable!()
    };
    ensure!(view.read_with(cx, |v, _| {
        matches!(
            &v.live.snapshot.as_ref().unwrap().pairing,
            Some(Pairing::Outgoing(offer))
                if ask.peer == local && ask.code == offer.code && offer.peer == id
        )
    })?);
    let other = peer.clone();
    cx.background_executor()
        .spawn(async move { other.pairing(PairingAction::Accept(ask.id)) })
        .await?;
    until(view, cx, "repaired the selected peer", |v| {
        v.devices
            .current()
            .is_some_and(|d| d.device_id == id && d.paired)
            && v.devices.total() == 1
            && peer.snapshot().paired_count == 1
    })
    .await?;
    println!("OK: unpair dismissal, synchronized removal, withdrawal and new pairing");
    Ok(())
}
