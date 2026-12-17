//! The same component as the Android fixture. Only physical key output is simulated.
use super::*;
use ExtensionAction::*;

fn catalog(host: &MobileHost, ready: impl Fn(&PluginCatalog) -> bool) -> PluginCatalog {
    until(&host.subscribe(), |_| ready(&host.library()));
    host.library()
}

fn card(host: &MobileHost, ready: impl Fn(&Extension) -> bool) -> Extension {
    catalog(host, |s| s.installed.first().is_some_and(&ready))
        .installed
        .remove(0)
}

fn enable(host: &MobileHost, receiver: bool) -> ExtensionKey {
    let path = std::env::var_os("SYNRA_HOTKEY_PACKAGE").expect("run scripts/hotkey.ps1");
    let token = host.begin_package().unwrap();
    for chunk in std::fs::read(path).unwrap().chunks(8192) {
        host.append_package(token.clone(), chunk.to_vec()).unwrap();
    }
    host.review_package(token).unwrap();
    let review = catalog(host, |s| s.review.is_some()).review.unwrap();
    assert_eq!(review.id, "@synra-plugin/hotkey");
    host.decide_install(review.token.clone(), true).unwrap();
    assert!(host.decide_install(review.token, false).is_err());
    let fresh = card(host, |_| true);
    assert!(!fresh.approved && !fresh.enabled && !fresh.active);
    assert!(host.manage(fresh.key.clone(), Enable).is_err());
    let grants = fresh
        .permissions
        .into_iter()
        .filter(|p| receiver || p.available)
        .map(|p| p.name)
        .collect();
    host.manage(fresh.key.clone(), Consent { grants }).unwrap();
    let approved = card(host, |p| p.approved);
    assert_eq!(host.manage(fresh.key, Enable), Err(MobileError::Stale));
    host.manage(approved.key, Enable).unwrap();
    card(host, |p| p.active).key
}

fn pair(a: &MobileHost, b: &MobileHost) {
    a.host.discover_local(&b.host).unwrap();
    let near = |s: &Home| s.devices.iter().any(|p| p.nearby);
    let home = until(&a.subscribe(), near);
    until(&b.subscribe(), near);
    a.device_action(home.epoch, DeviceAction::Pair, b.snapshot().local_id)
        .unwrap();
    let ask = until(&b.subscribe(), |s| s.pairing.is_some());
    b.device_action(
        ask.epoch,
        DeviceAction::Accept,
        ask.pairing.unwrap().request,
    )
    .unwrap();
    for host in [a, b] {
        until(&host.subscribe(), |s| {
            s.pairing.is_none() && s.devices.iter().any(|p| p.paired)
        });
    }
}

async fn executed(panel: &Panel, mut tree: PanelTree) {
    loop {
        if tree.nodes.iter().any(|n|matches!(&n.kind, ControlKind::Status{value}|ControlKind::Text{value} if value.contains("已执行"))) {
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
    let key = enable(&a, false);
    enable(&b, true);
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
