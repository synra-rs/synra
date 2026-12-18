use super::*;
use smol::block_on;

fn package(root: &Path, components: Value) -> Result<std::path::PathBuf> {
    let mut manifest: Value = serde_json::from_str(MANIFEST)?;
    manifest["runtime"]["view"]["components"] = components;
    package_guest(root, &manifest.to_string())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn unsupported_desktop_controls_block_only_the_window() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "desktop"))?;
    let path = package(dir.path(), json!({"desktop":["gestureSurface"]}))?;
    let request = review(&host, &path)?;
    let snapshot = host.snapshot();
    let review = snapshot.plugins.review.as_ref().unwrap();
    assert_eq!(review.missing_view_component, Some("gestureSurface"));
    host.manage_plugin(Install(request))?;
    let active = run(&host, card(&host, |_| true), "none")?;
    assert_eq!(active.missing_view_component, Some("gestureSurface"));
    assert!(!active.has_view);
    let error = block_on(host.open_plugin_page(active.key.clone()))
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("gestureSurface"), "{error:#}");
    assert_eq!(
        host.invoke_plugin(active.key, "targets", json!({}))?,
        json!({})
    );
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_mobile_declaration_cannot_enable_a_desktop_control() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (host, peer) = hosts(&dir)?;
    let path = package(dir.path(), json!({"mobile":["selectFile"]}))?;
    let active = run(&host, install(&host, &path)?, "none")?;
    discover(&host, &peer)?;
    // The guest adds a file selector as soon as it sees an online peer.
    for _ in 0..2 {
        let error = block_on(host.open_plugin_page(active.key.clone()))
            .err()
            .unwrap();
        assert!(format!("{error:#}").contains("SelectFile"), "{error:#}");
    }
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_new_peer_cannot_add_an_undeclared_control_to_a_live_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "sender"))?;
    let path = package(dir.path(), json!({}))?;
    let active = run(&host, install(&host, &path)?, "none")?;
    let mut page = block_on(host.open_plugin_page(active.key))?;
    let click = page.session().unwrap().activation(4).unwrap();
    let peer = Host::start(profile(&dir, "receiver"))?;
    discover(&host, &peer)?;
    let (_, offer) = prompt(&host, &peer)?;
    peer.pairing(Accept(offer))?;
    wait(&host, paired(peer.snapshot().local_id));
    discover(&host, &peer)?;
    let change = block_on(page.refresh()?);
    let error = page.apply(change).err().unwrap();
    assert!(format!("{error:#}").contains("SelectFile"), "{error:#}");
    assert!(page.session().is_none());
    assert!(page.activate(&click).is_err());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn a_controller_switched_after_start_uses_its_current_role() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "controller"))?;
    host.emulate_controller(true)?;
    let path = package(
        dir.path(),
        json!({"mobile":["gestureSurface"],"desktop":["gestureSurface"]}),
    )?;
    let request = review(&host, &path)?;
    assert_eq!(
        host.snapshot()
            .plugins
            .review
            .as_ref()
            .unwrap()
            .missing_view_component,
        None
    );
    host.manage_plugin(Install(request))?;
    let active = run(&host, card(&host, |_| true), "none")?;
    assert!(active.has_view);
    let page = block_on(host.open_plugin_page(active.key))?;
    assert!(page.session().is_some());
    Ok(())
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1"]
fn mobile_only_gestures_do_not_block_a_desktop_window() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (host, peer) = hosts(&dir)?;
    let path = package(
        dir.path(),
        json!({"desktop":["selectFile"],"mobile":["gestureSurface"]}),
    )?;
    let active = run(&host, install(&host, &path)?, "none")?;
    discover(&host, &peer)?;
    assert!(active.has_view);
    let page = block_on(host.open_plugin_page(active.key))?;
    assert!(
        page.session()
            .unwrap()
            .view()
            .unwrap()
            .component(6)
            .is_some()
    );
    Ok(())
}
