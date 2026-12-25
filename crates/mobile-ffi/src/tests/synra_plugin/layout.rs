use super::*;

pub(super) fn check(tree: &PanelTree) {
    assert_eq!(tree.shared_file_node, Some(23));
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
    assert!(tree.nodes.iter().any(|node|matches!(&node.kind,ControlKind::Navigation{back:false,label,..} if label=="我的文件")));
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
