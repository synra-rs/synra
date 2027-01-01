use super::*;

pub(super) fn check(tree: &PanelTree) {
    assert!(tree.nodes.iter().any(|node|matches!(&node.kind,ControlKind::Navigation{back:false,label,..} if label=="我的文件")));
    assert_eq!(tree.shared_file_node, Some(23));
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.id == 23 && matches!(n.kind, ControlKind::File))
    );
    check_direction(tree, false);
}

fn check_direction(tree: &PanelTree, get: bool) {
    let node = |id| tree.nodes.iter().find(|n| n.id == id).unwrap();
    for id in [43, 80, 84] {
        assert!(matches!(node(id).style, Some(ControlStyle::Device)));
    }
    assert!(matches!(&node(43).kind, ControlKind::Column {children} if children==&[87,80,90,84]));
    assert!(matches!(node(87).style, Some(ControlStyle::Menu)));
    let arrow = if get { "←" } else { "→" };
    assert!(matches!(&node(90).kind,ControlKind::Button {label, enabled:true} if label==arrow));
    assert!(matches!(node(42).style, Some(ControlStyle::ItemList)));
    if get {
        assert!(matches!(node(44).style, Some(ControlStyle::Copy)));
        assert!(matches!(node(46).style, Some(ControlStyle::Download)));
        assert_eq!(tree.shared_file_node, None);
        assert!(tree.nodes.iter().all(|n| !matches!(n.id, 21 | 23)));
    } else {
        assert!(matches!(node(45).style, Some(ControlStyle::Paste)));
        assert!(matches!(node(47).style, Some(ControlStyle::Upload)));
        assert!(tree.nodes.iter().all(|n| !matches!(n.id, 20 | 22 | 32)));
    }
}

pub(super) fn direction(panel: &Panel, get: bool) -> PanelTree {
    let tree = panel.tree().unwrap();
    let tab = if get { 89 } else { 88 };
    let tree = if tree
        .nodes
        .iter()
        .any(|n| n.id == tab && matches!(n.kind, ControlKind::Button { .. }))
    {
        block_on(panel.dispatch(tree.token, tab, None)).unwrap()
    } else {
        tree
    };
    let tree = if get && !tree.nodes.iter().any(|n| matches!(n.id, 22 | 32 | 31)) {
        block_on(smol::future::race(
            async {
                loop {
                    assert!(panel.changed().await);
                    if let Some(next) = panel.observe().await.unwrap()
                        && next.nodes.iter().any(|n| matches!(n.id, 22 | 32 | 31))
                    {
                        return next;
                    }
                }
            },
            async {
                smol::Timer::after(Duration::from_secs(8)).await;
                panic!("file route did not resolve")
            },
        ))
    } else {
        tree
    };
    check_direction(&tree, get);
    tree
}
