//! Both ends use Starter without the Synra plugin.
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
                "device:list"
                    | "device:send:*"
                    | "file:transfer:send"
                    | "file:transfer:read"
                    | "file:transfer:cancel"
            )
        },
    );
    install(
        &b,
        std::path::Path::new(&package),
        "@synra-plugin/starter",
        false,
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
    assert!(b.snapshot().requests.is_empty());
    block_on(panel.decide_file(file.token, true)).unwrap();

    let pending = until(&b.subscribe(), |s| {
        s.requests
            .iter()
            .any(|r| r.status == TransferStatus::Pending)
    });
    let offer = &pending.requests[0];
    assert_eq!(offer.received, 0);
    b.incoming_file(pending.epoch, offer.token.clone(), ReceiveAction::Accept)
        .unwrap();
    until_delivery(&b, |rows| {
        rows.iter().any(|r| r.status == TransferStatus::Received)
    });
    assert!(b.snapshot().requests.is_empty());
    let snapshot = b.host.snapshot();
    let row = &snapshot.transfers[0];
    assert_eq!(row.recipient().unwrap().as_str(), "@synra-plugin/starter");
    assert_eq!(
        std::fs::read(row.saved_path.as_ref().unwrap()).unwrap(),
        b"notes"
    );
    assert_eq!(b.library().installed.len(), 1);
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
