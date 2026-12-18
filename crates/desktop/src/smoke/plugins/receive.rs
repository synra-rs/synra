//! Reverse direction. The receiving window must offer review as a separate action.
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
    peer.manage_plugin(Install(review.review.as_ref().unwrap().request))?;
    let installed = wait(|library| !library.installed.is_empty())?;
    peer.manage_plugin(Consent(installed.installed[0].key.clone(), vec![]))?;
    let approved = wait(|library| library.installed[0].approved)?;
    peer.manage_plugin(Enable(approved.installed[0].key.clone()))?;
    let running = wait(|library| library.installed[0].active)?;
    peer.plan_sync_to(running.installed[0].key.clone(), target)?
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
            .any(|t| t.is_plugin() && t.status == state)
    };
    until(view, cx, "plugin request", |v| {
        has(v, TransferState::Pending)
    })
    .await?;
    draw(cx, "sync-incoming.png")?;
    click(cx, 2)?;
    until(view, cx, "plugin received", |v| {
        has(v, TransferState::Received)
    })
    .await?;
    sent.await?;
    draw(cx, "sync-received.png")?;
    click(cx, 1)?;
    ready(view, cx, "received package review", |p| {
        p.review.as_ref().is_some_and(|r| r.id.as_str() == ID)
    })
    .await?;
    draw(cx, "sync-review.png")?;
    click(cx, 1)?;
    ready(view, cx, "cancel review", |p| {
        p.review.is_none() && p.installed.len() == 1
    })
    .await?;
    println!(
        "OK: incoming plugin, explicit acceptance, review from history, cancel before install"
    );
    Ok(())
}
