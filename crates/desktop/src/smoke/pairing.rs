use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, bail, ensure};
use gpui::{AsyncApp, WindowHandle};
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
) -> Result<()> {
    until(view, cx, "initial snapshot", |v| v.live.snapshot.is_some()).await?;
    draw(cx, "home.png")?;
    key(cx, "ctrl-2")?;
    ensure!(
        view.read_with(cx, |v, _| v.page == crate::workspace::Page::Devices)?,
        "device shortcut"
    );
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
    super::transfer::run(view, dir.path(), peer.clone(), cx, draw, key).await?;
    cx.background_executor()
        .spawn(async move { peer.shutdown(Duration::from_secs(3)) })
        .await?;
    println!("OK: UDP discovery, matching codes, Tab and Enter, pairing persisted on both hosts");
    Ok(())
}
