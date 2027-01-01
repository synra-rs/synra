//! In the reverse direction, only an explicit acceptance can install and enable.
use super::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use synra_host::{DeviceId, Host, PluginAction::*, TransferState, plugin_fixture};

const ID: &str = "@acme/receive-check";

fn send(peer: &Host, target: DeviceId) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let wait = |ready: fn(&PluginLibrary) -> bool| -> Result<_> {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let current = peer.snapshot().plugins.clone();
            if ready(&current) {
                return Ok(current);
            }
            ensure!(Instant::now() < deadline, "peer did not become ready");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    peer.manage_plugin(Review(plugin_fixture(dir.path(), ID, "1.0.0", &[])?))?;
    let review = wait(|library| library.review.is_some())?;
    peer.manage_plugin(InstallAndEnable(review.review.as_ref().unwrap().request))?;
    let running = wait(|library| library.find_by_id(ID).is_some_and(|card| card.active))?;
    peer.plan_sync_to(running.find_by_id(ID).unwrap().key.clone(), target)?
        .confirm()
        .map_err(Into::into)
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    peer: Arc<Host>,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let local = view.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().local_id)?;
    let sent = cx
        .background_executor()
        .spawn(async move { send(&peer, local) });
    key(cx, "ctrl-1")?;
    let has = |v: &Workspace, state| {
        v.live
            .snapshot
            .as_ref()
            .unwrap()
            .transfers
            .iter()
            .any(|t| t.is_plugin() && t.file_name.contains(ID) && t.status == state)
    };
    until(view, cx, "plugin request", |v| {
        has(v, TransferState::Pending)
    })
    .await?;
    draw(cx, "sync-incoming.png")?;
    ensure!(view.read_with(cx, |v, _| {
        v.live
            .snapshot
            .as_ref()
            .unwrap()
            .plugins
            .find_by_id(ID)
            .is_none()
    })?);
    click(cx, 3)?;
    until(view, cx, "review received plugin", |v| {
        has(v, TransferState::Reviewing) && !v.command_pending()
    })
    .await?;
    draw(cx, "sync-review.png")?;
    ensure!(view.read_with(cx, |v, _| {
        v.live
            .snapshot
            .as_ref()
            .unwrap()
            .plugins
            .find_by_id(ID)
            .is_none()
    })?);
    click(cx, 3)?;
    until(view, cx, "plugin received", |v| {
        has(v, TransferState::Received)
    })
    .await?;
    sent.await?;
    ready(view, cx, "activate received plugin", |p| {
        p.review.is_none()
            && p.find_by_id(ID)
                .is_some_and(|card| card.approved && card.enabled && card.active)
    })
    .await?;
    draw(cx, "sync-received.png")?;
    key(cx, "ctrl-3")?;
    println!("OK: incoming plugin installed and enabled only after explicit acceptance");
    Ok(())
}
