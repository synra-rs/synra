//! The same component as the Android fixture. Only physical key output is simulated.
use super::*;
use ExtensionAction::*;

use super::peers::{hotkey, pair};

fn controller(
    root: &tempfile::TempDir,
) -> (Arc<MobileHost>, Arc<MobileHost>, ExtensionKey, Arc<Panel>) {
    let start = |name: &str| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let a = start("controller");
    let b = start("receiver");
    pair(&a, &b);
    a.host.emulate_controller(true).unwrap();
    b.host.record_simulated_keys().unwrap();
    let key = hotkey(&a, false);
    hotkey(&b, true);
    for (host, available) in [(&a, false), (&b, true)] {
        let plugin = super::peers::card(host, |p| p.active);
        let keys = plugin
            .permissions
            .iter()
            .find(|p| p.name == "platform:simulate-keys")
            .unwrap();
        assert_eq!(keys.available, available);
    }
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key.clone())).unwrap();
    (a, b, key, panel)
}

async fn executed(panel: &Panel, mut tree: PanelTree) -> PanelTree {
    loop {
        let delivered = |node: &Control| match &node.kind {
            ControlKind::Status { value } | ControlKind::Text { value } => value.contains("已执行"),
            _ => false,
        };
        if tree.nodes.iter().any(delivered) {
            return tree;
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
    let (a, b, key, panel) = controller(&root);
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

/// Measure from the binding boundary without Compose, input injection or adb.
#[test]
#[ignore = "requires SYNRA_HOTKEY_PACKAGE and isolated loopback hosts"]
fn serial_receipt_latency() {
    use std::time::Instant;
    let root = tempfile::tempdir().unwrap();
    let (a, b, _, panel) = controller(&root);
    let token = panel.tree().unwrap().token;
    let mut grid = block_on(panel.dispatch(token, 10, None)).unwrap();
    let mut samples = Vec::new();
    for i in 1..=100 {
        let start = Instant::now();
        let sent = block_on(panel.dispatch(grid.token, 100, None)).unwrap();
        let dispatch = start.elapsed();
        grid = block_on(smol::future::race(executed(&panel, sent), async {
            smol::Timer::after(Duration::from_secs(8)).await;
            let tree = panel.tree().unwrap();
            for node in tree.nodes {
                match node.kind {
                    ControlKind::Text { value } | ControlKind::Status { value } => {
                        eprintln!("{value}")
                    }
                    _ => {}
                }
            }
            panic!(
                "missing execution receipt at {i}, recorded {}",
                b.host.simulated_keys().unwrap().len()
            );
        }));
        let total = start.elapsed();
        assert_eq!(b.host.simulated_keys().unwrap().len(), i);
        samples.push([dispatch, total]);
        // Allow up to 40 sends/s against the real 50/s network budget.
        if i % 25 == 0 {
            a.host.discover_local(&b.host).unwrap();
        }
        std::thread::sleep(Duration::from_millis(25).saturating_sub(start.elapsed()));
    }
    for (column, label) in ["dispatch", "receipt"].into_iter().enumerate() {
        samples.sort_unstable_by_key(|s| s[column]);
        eprintln!(
            "{label} n=100 min/p50/p95/p99/max: {:?}",
            [0, 49, 94, 98, 99].map(|i: usize| samples[i][column])
        );
    }
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
