//! A hidden real main window wakes on pending work. Waking never answers it.
use std::sync::Arc;

use synra_host::{Host, Network, Pairing, PairingAction, TransferAction, TransferState};

use super::*;

pub(super) async fn exercise(main: Main, slot: Arc<HostSlot>, cx: &mut AsyncApp) -> Result<()> {
    ensure!(!main.update(cx, |_, w, _| native::visible(w))??);
    let host = slot.get().unwrap();
    ensure!(!host.snapshot().notify_on_receive());
    let local = host.snapshot().local_id;
    let setup = slot.clone();
    let (dir, peer) = cx
        .background_executor()
        .spawn(async move {
            let dir = tempfile::tempdir()?;
            let peer = Arc::new(Host::start(HostConfig {
                directory: dir.path().join("guest"),
                network: Network::Loopback,
                display_name: Some("Guest".into()),
            })?);
            setup.get().unwrap().discover_local(&peer)?;
            Ok::<_, anyhow::Error>((dir, peer))
        })
        .await?;
    let remote = peer.snapshot().local_id;
    until(cx, "discovery while hidden", |_| {
        Ok(host.snapshot().nearby.contains(&remote) && peer.snapshot().nearby.contains(&local))
    })
    .await?;
    let sender = peer.clone();
    cx.background_executor()
        .spawn(async move { sender.pairing(PairingAction::Start(local)) })
        .await?;
    until(cx, "pairing wake", |cx| {
        Ok(main.update(cx, |_, w, _| native::visible(w))??
            && matches!(host.snapshot().pairing, Some(Pairing::Incoming(_))))
    })
    .await?;
    let ask = host.snapshot().pairing.as_ref().unwrap().id();
    let target = slot.clone();
    cx.background_executor()
        .spawn(async move { target.get().unwrap().pairing(PairingAction::Accept(ask)) })
        .await?;
    until(cx, "paired", |_| {
        Ok(host
            .snapshot()
            .devices
            .iter()
            .any(|r| r.device_id == remote && r.paired)
            && peer
                .snapshot()
                .devices
                .iter()
                .any(|r| r.device_id == local && r.paired))
    })
    .await?;

    main.update(cx, |view, w, cx| {
        native::hide(w)?;
        view.set_host_visible(false, cx);
        Ok::<_, anyhow::Error>(())
    })??;
    until(cx, "hidden again", |cx| {
        Ok(!main.update(cx, |_, w, _| native::visible(w))??)
    })
    .await?;
    let filename = dir.path().join("example.txt");
    std::fs::write(&filename, "must be declined")?;
    let sender = peer.clone();
    let send = cx
        .background_executor()
        .spawn(async move { sender.send_loopback_fixture(local, &filename) });
    until(cx, "pending transfer wake", |cx| {
        Ok(main.update(cx, |_, w, _| native::visible(w))??
            && host
                .snapshot()
                .transfers
                .iter()
                .any(|t| t.status == TransferState::Pending))
    })
    .await?;
    let request = host.snapshot().transfers[0].id;
    let action = slot.clone();
    cx.background_executor()
        .spawn(async move {
            action
                .get()
                .unwrap()
                .transfer(TransferAction::Decline(request))
        })
        .await?;
    ensure!(send.await.is_err());
    until(cx, "decline published", |cx| {
        main.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .transfers
                .iter()
                .any(|row| row.id == request && row.status == TransferState::Declined)
        })
    })
    .await?;
    let file = dir.path().join("private.txt");
    std::fs::write(&file, "a real verified transfer")?;
    receive(main, &slot, &peer, &file, false, cx).await?;
    system::enable_alerts(main, cx).await?;
    receive(main, &slot, &peer, &file, true, cx).await?;
    println!("OK: muted approval, saved files and a single simulated tray alert without waking");
    cx.background_executor()
        .spawn(async move { peer.shutdown(Duration::from_secs(4)) })
        .await?;
    dir.close()?;
    println!(
        "OK: pairing and attachment requests restore the hidden main window without granting consent"
    );
    Ok(())
}

async fn receive(
    main: Main,
    slot: &Arc<HostSlot>,
    peer: &Arc<Host>,
    file: &std::path::Path,
    enabled: bool,
    cx: &mut AsyncApp,
) -> Result<()> {
    let host = slot.get().unwrap();
    let local = host.snapshot().local_id;
    let sender = peer.clone();
    let path = file.to_owned();
    ensure!(main.read_with(cx, |v, _| v.system.receipts.submitted == 0)?);
    let sending = cx
        .background_executor()
        .spawn(async move { sender.send_loopback_fixture(local, &path) });
    until(cx, "ordinary file approval", |cx| {
        main.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .transfers
                .iter()
                .any(|row| row.status == TransferState::Pending)
        })
    })
    .await?;
    let id = host
        .snapshot()
        .transfers
        .iter()
        .find(|row| row.status == TransferState::Pending)
        .unwrap()
        .id;
    main.update(cx, |view, w, cx| {
        native::hide(w)?;
        view.set_host_visible(false, cx);
        Ok::<_, anyhow::Error>(())
    })??;
    until(cx, "hidden before completion", |cx| {
        Ok(!main.update(cx, |_, w, _| native::visible(w))??)
    })
    .await?;
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move { owner.get().unwrap().transfer(TransferAction::Accept(id)) })
        .await?;
    sending.await?;
    until(cx, "file saved and receipt processed", |cx| {
        main.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .transfers
                .iter()
                .any(|row| row.id == id && row.status == TransferState::Received)
                && v.system.receipts.submitted == usize::from(enabled)
                && !v.system.receipts.sending()
                && !v.system.receipts.send_failed
        })
    })
    .await?;
    ensure!(!main.update(cx, |_, w, _| native::visible(w))??);
    main.update(cx, |view, w, cx| {
        native::show(w, false)?;
        view.set_host_visible(true, cx);
        Ok::<_, anyhow::Error>(())
    })??;
    until(cx, "manually restored", |cx| {
        main.update(cx, |_, w, _| native::visible(w))?
    })
    .await
}
