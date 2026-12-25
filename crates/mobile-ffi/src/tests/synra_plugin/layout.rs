use super::*;
use std::fs;

pub(super) fn check(tree: &PanelTree, package: &Path) {
    let labels: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            ControlKind::Button {
                label,
                enabled: true,
            } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    // CI may still use the previously pinned plugin. Determine the contract
    // from its package, never from the projection under test.
    let manifest = package.with_file_name("manifest.json");
    let source: serde_json::Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    if source["runtime"]["headless"]["hints"].is_null() {
        assert_eq!(labels, ["复制电脑选中", "发送复制内容", "获取电脑选中文件"]);
        assert!(tree.nodes.iter().all(|n| n.style.is_none()));
        return;
    }
    assert_eq!(labels, ["复制到手机", "发送到电脑", "获取电脑文件"]);
    let role = |id| {
        tree.nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap()
            .style
            .as_ref()
    };
    assert!(matches!(role(40), Some(ControlStyle::Section)));
    assert!(matches!(role(41), Some(ControlStyle::Section)));
    assert!(matches!(role(43), Some(ControlStyle::Device)));
    assert!(matches!(role(44), Some(ControlStyle::Copy)));
    assert!(matches!(role(45), Some(ControlStyle::Paste)));
    assert!(matches!(role(46), Some(ControlStyle::Download)));
    assert!(matches!(role(47), Some(ControlStyle::Upload)));
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.id == 23 && matches!(n.kind, ControlKind::File))
    );
}
