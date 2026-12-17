//! The same component as the Android fixture. Only physical key output is simulated.
use super::*;
use ExtensionAction::*;

use super::peers::{hotkey, pair};

async fn executed(panel: &Panel, mut tree: PanelTree) {
    loop {
        let delivered = |node: &Control| match &node.kind {
            ControlKind::Status { value } | ControlKind::Text { value } => value.contains("已执行"),
            _ => false,
        };
        if tree.nodes.iter().any(delivered) {
            return;
        }
        assert!(panel.changed().await);
        if let Some(next) = panel.observe().await.unwrap() {
            tree = next;
        }
    }
}

#[test]
#[ignore = "needs SYNRA_HOTKEY_PACKAGE from scripts/hotkey.ps1 or scripts/android-fixture.ps1"]
fn mobile_panel_rejects_duplicate_hidden_and_revoked_actions() {
    let root = tempfile::tempdir().unwrap();
    let start = |name: &str| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let a = start("controller");
    let b = start("receiver");
    pair(&a, &b);
    a.host.emulate_controller(true).unwrap();
    b.host.record_simulated_keys().unwrap();
    let key = hotkey(&a, false);
    hotkey(&b, true);
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key.clone())).unwrap();
    let token = panel.tree().unwrap().token;
    let grid = block_on(panel.dispatch(token, 10, None)).unwrap();
    assert!(
        grid.nodes
            .iter()
            .any(|n| matches!(n.kind, ControlKind::Grid { .. }))
    );
    let press = |token| block_on(panel.dispatch(token, 100, None));
    let sent = press(grid.token.clone()).unwrap();
    assert!(matches!(press(grid.token), Err(MobileError::Stale)));
    block_on(smol::future::race(executed(&panel, sent), async {
        smol::Timer::after(Duration::from_secs(8)).await;
        panic!("missing Hotkey execution receipt");
    }));
    let old = panel.tree().unwrap().token;
    panel.hide();
    assert!(panel.tree().is_err());
    let resumed = block_on(panel.refresh()).unwrap();
    assert!(matches!(press(old), Err(MobileError::Stale)));
    a.manage(key, Revoke).unwrap();
    assert!(!block_on(panel.changed()));
    assert!(panel.tree().is_err());
    assert!(press(resumed.token).is_err());
    panel.dismiss();
    assert_eq!(b.host.simulated_keys().unwrap().len(), 1);
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
