use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, bail, ensure};
use gpui::{AsyncApp, EntityInputHandler, WindowHandle};
use synra_host::{Host, HostConfig, Network, Pairing, PairingAction};
use tempfile::TempDir;

use crate::{Source, workspace::Workspace};

pub(super) fn profile(dir: &TempDir, name: &str) -> HostConfig {
    HostConfig {
        directory: dir.path().join(name),
        display_name: Some(name.to_owned()),
        network: Network::Loopback,
    }
}

pub(super) async fn until(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    message: &str,
    ready: impl Fn(&Workspace) -> bool,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if view.read_with(cx, |view, _| ready(view))? {
            return Ok(());
        }
        if let Some(error) = view.read_with(cx, |view, _| view.error.clone())? {
            bail!("{message}: {error}");
        }
        ensure!(Instant::now() < deadline, "{message}");
        cx.background_executor()
            .timer(Duration::from_millis(15))
            .await;
    }
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    dir: &TempDir,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<Arc<Host>> {
    until(view, cx, "initial snapshot", |v| v.live.snapshot.is_some()).await?;
    draw(cx, "home.png")?;
    // Hidden windows have no platform frame loop. Deliver the post-render callback.
    gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.simulate_next_frame(cx))?;
    key(cx, "ctrl-2")?;
    ensure!(
        view.read_with(cx, |v, _| v.page == crate::workspace::Page::Devices)?,
        "device shortcut"
    );
    super::device::scan(view, cx, &key).await?;
    let Source::Live(_, host) = view.read_with(cx, |v, _| v.source.clone())? else {
        bail!("expected isolated profile");
    };
    let config = profile(dir, "Pocket");
    let peer = cx
        .background_executor()
        .spawn(async move {
            let peer = Arc::new(Host::start(config)?);
            let local = host.get().ok_or_else(|| anyhow::anyhow!("missing host"))?;
            local.discover_local(&peer)?;
            Ok::<_, anyhow::Error>(peer)
        })
        .await?;
    let id = peer.snapshot().local_id;
    until(view, cx, "UDP discovery", |v| {
        v.devices.is_selected(id)
            && peer
                .snapshot()
                .nearby
                .contains(&v.live.snapshot.as_ref().unwrap().local_id)
    })
    .await?;
    draw(cx, "nearby.png")?;
    super::device::refuse(view, &peer, cx, &draw, &key).await?;
    // Hide this peer in the local list. Global search must use the full snapshot.
    view.update(cx, |v, w, cx| {
        v.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, "absent", w, cx)
        });
        v.devices.set_filter(crate::model::Filter::Blocked);
    })?;
    ensure!(view.read_with(cx, |v, _| v.devices.len() == 0)?);
    key(cx, "ctrl-k")?;
    view.update(cx, |v, w, cx| {
        let palette = v
            .palette
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("global search not open"))?;
        palette.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, "Pocket", w, cx)
        });
        // Deliver Enter in the same update, before the next draw. A dispatched
        // key in a separate update may already have triggered a fresh frame.
        v.refresh_palette(cx);
        v.key(
            &gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse("enter").unwrap(),
                is_held: false,
                prefer_character_input: false,
            },
            w,
            cx,
        );
        ensure!(v.palette.is_some());
        Ok::<_, anyhow::Error>(())
    })??;
    gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    ensure!(view.read_with(cx, |v, _| v.palette.is_some())?);
    key(cx, "enter")?;
    ensure!(view.update(cx, |v, w, cx| {
        v.palette.is_none()
            && v.list_focus.is_focused(w)
            && v.devices
                .current()
                .is_some_and(|d| d.device_id == id && !d.paired)
            && v.field.read(cx).valid_text() == Some("")
            && v.live.snapshot.as_ref().unwrap().pairing.is_none()
    })?);
    // The host retains sightings. Replay removal and replacement in the window
    // projection only, after a real search has selected the peer.
    key(cx, "tab")?;
    view.update(cx, |v, w, cx| {
        ensure!(v.device_action_focus.is_focused(w));
        let snapshot = v.live.snapshot.clone().unwrap();
        let mut namesake = v.devices.current().unwrap().clone();
        namesake.device_id = synra_host::Catalog::Sample(1)
            .load(&std::sync::atomic::AtomicBool::new(false))?[0]
            .device_id;
        v.devices.update(vec![namesake].into(), Arc::default());
        v.follow_device_focus(w, cx);
        ensure!(v.devices.current().is_none() && v.list_focus.is_focused(w));
        v.devices.update(Arc::default(), Arc::default());
        v.follow_device_focus(w, cx);
        ensure!(gpui::Focusable::focus_handle(&v.field, cx).is_focused(w));
        v.devices
            .update(snapshot.devices.clone(), snapshot.nearby.clone());
        ensure!(v.devices.current().is_none());
        v.devices.select(id);
        v.list_focus.focus(w, cx);
        Ok::<_, anyhow::Error>(())
    })??;
    println!("OK: removed search target leaves focus on the list or search field");
    key(cx, "ctrl-k")?;
    let local = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().local_id)?;
    let sender = peer.clone();
    cx.background_executor()
        .spawn(async move { sender.pairing(PairingAction::Start(local)) })
        .await?;
    until(view, cx, "incoming pairing prompt", |v| {
        matches!(
            v.live.snapshot.as_ref().unwrap().pairing,
            Some(Pairing::Incoming(_))
        ) && matches!(peer.snapshot().pairing, Some(Pairing::Outgoing(_)))
    })
    .await?;
    let Some(Pairing::Outgoing(offer)) = &peer.snapshot().pairing else {
        bail!("missing offer")
    };
    ensure!(
        view.read_with(cx, |v, _| matches!(
            &v.live.snapshot.as_ref().unwrap().pairing,
            Some(Pairing::Incoming(ask)) if ask.code == offer.code && ask.peer == id
        ))?,
        "codes differ"
    );
    view.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
    draw(cx, "incoming.png")?;
    key(cx, "ctrl-k")?;
    ensure!(view.read_with(cx, |v, _| v.palette.is_none())?);
    println!("OK: global search reveals a filtered device and yields to incoming pairing");
    view.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
    key(cx, "tab")?;
    key(cx, "enter")?;
    until(view, cx, "keyboard acceptance and durable pairing", |v| {
        v.devices
            .current()
            .is_some_and(|card| card.device_id == id && card.paired)
            && peer
                .snapshot()
                .devices
                .iter()
                .any(|card| card.device_id == local && card.paired)
    })
    .await?;
    draw(cx, "paired.png")?;
    super::device::reconnect(view, &peer, cx, &draw, &key).await?;
    super::transfer::run(view, dir.path(), peer.clone(), cx, draw, key).await?;
    println!("OK: UDP discovery, matching codes, Tab and Enter, pairing persisted on both hosts");
    Ok(peer)
}
