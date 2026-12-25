//! Native controls use the same status component, independently of the
//! plugin's message subscription and without invoking keys or pointer input.
use super::{peers::*, *};
use std::{path::Path, time::Instant};

fn check(a: &MobileHost, panel: &Panel, expected: &str) -> PanelTree {
    assert!(
        panel
            .tree()
            .unwrap()
            .nodes
            .iter()
            .all(|node| node.style.is_none())
    );
    let prior = a.host.plugin_events().unwrap().1.delivered;
    let token = panel.tree().unwrap().token;
    block_on(panel.dispatch(token, 120, None)).unwrap();
    let start = Instant::now();
    while a.host.plugin_events().unwrap().1.delivered == prior {
        assert!(start.elapsed() < Duration::from_secs(7));
        std::thread::sleep(Duration::from_millis(10));
    }
    let tree = block_on(panel.refresh()).unwrap();
    assert!(tree.nodes.iter().any(|node| matches!(&node.kind,
        ControlKind::Text { value } if node.id == 121 && value.contains(expected))));
    assert!(!tree.nodes.iter().any(|n| matches!(n.id, 21 | 100)));
    tree
}

fn exercise(name: &str, permission: Option<&str>) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    a.host.emulate_controller(true).unwrap();
    let pointer = b.host.record_pointer().unwrap();
    b.host.record_simulated_keys().unwrap();
    let var = format!("SYNRA_{}_PACKAGE", name.to_ascii_uppercase());
    let package = std::env::var_os(var).unwrap();
    let path = Path::new(&package);
    let id = format!("@synra-plugin/{name}");
    let key = install_with(&a, path, &id, |p| {
        matches!(p.name.as_str(), "device:list" | "device:send:*")
    });
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    let click = |node| block_on(panel.dispatch(panel.tree().unwrap().token, node, None)).unwrap();
    click(10);
    check(&a, &panel, "未安装");
    let offer = click(122).sync_offer.unwrap();
    assert_eq!(offer.peer_id, b.snapshot().local_id);
    assert_eq!(offer.plugin_id, id);
    panel.decide_sync(offer.token.clone(), false).unwrap();
    assert!(panel.decide_sync(offer.token, true).is_err());
    assert!(b.snapshot().packages.is_empty());

    install_with(&b, path, &id, |p| Some(p.name.as_str()) == permission);
    let status = match name {
        "starter" => "已启用",
        _ if permission.is_some() => "已授予此权限",
        _ => "未授予此权限",
    };
    a.host.discover_local(&b.host).unwrap();
    let result = check(&a, &panel, status);
    assert!(!result.nodes.iter().any(|n| n.id == 122));
    let actions = click(25);
    assert!(actions.nodes.iter().any(|n| n.id == 120));
    assert!(b.host.simulated_keys().unwrap().is_empty());
    assert!(b.host.snapshot().pointer.is_none());
    assert!(pointer.try_recv().is_err());
    assert!(b.host.snapshot().approval.is_none());
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn starter_checks_installation_before_asking_about_permissions() {
    exercise("starter", None);
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn hotkey_reports_missing_key_access_without_pressing_keys() {
    exercise("hotkey", None);
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn touchpad_checks_pointer_access_without_opening_a_session() {
    exercise("touchpad", Some("platform:control-pointer"));
}
