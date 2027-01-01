//! Inspect exactly one installed plugin and cancel a request while the server
//! still holds its reply. No public registry or user profile is involved.
use super::*;
use crate::smoke::registry;
use std::net::{TcpListener, TcpStream};
use synra_host::{PluginAction, UpdateSources};

const ID: &str = "@acme/roundtrip";
const INDEX: &[u8] =
    br#"{"name":"@acme/roundtrip","versions":[{"version":"1.2.0","tarball":"plugin.tgz"}]}"#;

async fn incoming(listener: &TcpListener, cx: &mut AsyncApp) -> Result<TcpStream> {
    let server = listener.try_clone()?;
    cx.background_executor()
        .spawn(async move { registry::request(&server, "/@acme/roundtrip.json") })
        .await
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let sources = UpdateSources::from_draft(&format!("static:http://{}", listener.local_addr()?))?;
    let (baseline, target) = view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        (
            library.sources.clone(),
            library.find_by_id(ID).unwrap().key.clone(),
        )
    })?;
    view.update(cx, |v, _, cx| {
        v.plugin_command(PluginAction::Sources(baseline.clone(), sources.clone()), cx)
    })?;
    ready(view, cx, "temporary registry", |p| p.sources == sources).await?;
    more(view, cx, click, 2)?;
    ensure!(view.read_with(cx, |v, _| {
        v.page == Page::Settings
            && v.settings.updates.as_ref().and_then(|u| u.target()) == Some(&target)
    })?);
    draw(cx, "installed-updates.png")?;
    ensure!(listener.accept().unwrap_err().kind() == std::io::ErrorKind::WouldBlock);

    click(cx, 3)?;
    let first = incoming(&listener, cx).await?;
    draw(cx, "check-pending.png")?;
    click(cx, 2)?;
    ensure!(view.read_with(cx, |v, _| {
        v.settings
            .updates
            .as_ref()
            .unwrap()
            .checking
            .as_ref()
            .is_some_and(|p| p.ticket.cancelled())
    })?);
    registry::respond(first, INDEX)?;
    until(view, cx, "cancel check", |v| {
        v.settings
            .updates
            .as_ref()
            .is_some_and(|u| u.cancelled && u.checking.is_none())
    })
    .await?;
    ensure!(view.read_with(cx, |v, _| {
        v.live.snapshot.as_ref().unwrap().plugins.checks.is_empty()
    })?);
    draw(cx, "check-cancelled.png")?;

    click(cx, 3)?;
    registry::respond(incoming(&listener, cx).await?, b"invalid")?;
    until(view, cx, "malformed registry response", |v| {
        v.settings.error.is_some()
    })
    .await?;
    draw(cx, "check-failed.png")?;
    click(cx, 3)?;
    registry::respond(incoming(&listener, cx).await?, INDEX)?;
    until(view, cx, "retry update check", |v| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        v.settings.error.is_none()
            && v.settings
                .updates
                .as_ref()
                .is_some_and(|u| u.checking.is_none())
            && library.checks.len() == 1
            && library.checks[0].plugin_id == ID
            && library.checks[0].available.as_deref() == Some("1.2.0")
    })
    .await?;
    draw(cx, "check-result.png")?;

    click(cx, 3)?;
    let late = incoming(&listener, cx).await?;
    let ticket = view.read_with(cx, |v, _| {
        v.settings
            .updates
            .as_ref()
            .unwrap()
            .checking
            .as_ref()
            .unwrap()
            .ticket
            .clone()
    })?;
    key(cx, "escape")?;
    ensure!(ticket.cancelled());
    registry::respond(late, INDEX)?;
    ensure!(view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        v.page == Page::Plugins
            && v.installed
                .index
                .current(library)
                .is_some_and(|p| p.key == target)
    })?);
    view.update(cx, |v, _, cx| {
        v.plugin_command(PluginAction::Sources(sources, baseline.clone()), cx)
    })?;
    ready(view, cx, "restore sources", |p| p.sources == baseline).await?;
    println!("OK: selected plugin update, cancellation, invalid index, retry and leave");
    Ok(())
}
