//! Starter can send files and check setup before the peer has installed it.
use super::{peers::*, *};

#[test]
#[ignore = "requires SYNRA_STARTER_PACKAGE from scripts/starter.ps1"]
fn mobile_starter_sends_with_only_file_and_target_permissions() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&root);
    a.host.emulate_controller(true).unwrap();
    let package = std::env::var_os("SYNRA_STARTER_PACKAGE").unwrap();
    let key = install_with(
        &a,
        std::path::Path::new(&package),
        "@synra-plugin/starter",
        |p| {
            matches!(
                p.name.as_str(),
                "device:list" | "device:send:*" | "file:transfer:send" | "file:transfer:read"
            )
        },
    );
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    let initial = panel.tree().unwrap();
    let picker = block_on(panel.dispatch(initial.token, 80, None)).unwrap();
    let node = picker
        .nodes
        .iter()
        .find(|n| matches!(n.kind, ControlKind::File))
        .unwrap();
    let token = panel.begin_file(picker.token, node.id).unwrap().token;
    panel.append_file(token.clone(), b"notes".to_vec()).unwrap();
    let file = panel.finish_file(token, "便签.txt".into()).unwrap();
    assert_eq!(file.peer_id, b.snapshot().local_id);
    assert!(b.snapshot().files.is_empty());
    block_on(panel.decide_file(file.token, true)).unwrap();

    let pending = until(&b.subscribe(), |s| {
        s.files.iter().any(|r| r.status == TransferStatus::Pending)
    });
    let offer = &pending.files[0];
    assert_eq!(offer.received, 0);
    b.incoming_file(pending.epoch, offer.token.clone(), ReceiveAction::Accept)
        .unwrap();
    let saved = until(&b.subscribe(), |s| {
        s.files.iter().any(|r| r.status == TransferStatus::Received)
    });
    let page = b.saved_files(saved.epoch.clone(), None).unwrap();
    assert_eq!(page.files.len(), 1);
    let reader = b
        .open_saved_file(saved.epoch, page.files[0].id.clone())
        .unwrap();
    assert_eq!(reader.next_chunk().unwrap(), b"notes");
    assert!(b.library().installed.is_empty());
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}

#[test]
#[ignore = "requires SYNRA_STARTER_PACKAGE from scripts/starter.ps1"]
fn mobile_starter_checks_missing_peer_and_cancels_sync() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&root);
    a.host.emulate_controller(true).unwrap();
    let package = std::env::var_os("SYNRA_STARTER_PACKAGE").unwrap();
    let key = install_with(
        &a,
        std::path::Path::new(&package),
        "@synra-plugin/starter",
        |p| matches!(p.name.as_str(), "device:list" | "device:send:*"),
    );
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    let click = |node| block_on(panel.dispatch(panel.tree().unwrap().token, node, None)).unwrap();
    click(10);
    let prior = a.host.plugin_events().unwrap().1.delivered;
    click(120);
    let start = std::time::Instant::now();
    while a.host.plugin_events().unwrap().1.delivered == prior {
        assert!(start.elapsed() < Duration::from_secs(7));
        std::thread::sleep(Duration::from_millis(10));
    }
    block_on(panel.refresh()).unwrap();
    let offer = click(122).sync_offer.unwrap();
    assert_eq!(offer.peer_id, b.snapshot().local_id);
    assert_eq!(offer.plugin_id, "@synra-plugin/starter");
    panel.decide_sync(offer.token.clone(), false).unwrap();
    assert!(panel.decide_sync(offer.token, true).is_err());
    assert!(b.snapshot().packages.is_empty());
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
