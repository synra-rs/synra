//! Exercise the native layout with arbitrary IDs, labels and bindings.
use super::*;
use synra_host::view::GroupRole;

fn pair(malformed: bool) -> Tree {
    let group = |id, role, children: Vec<u32>| Node {
        id,
        component: Component::Group {
            role,
            children: children.into(),
        },
    };
    let text = |id, value: &str| Node {
        id,
        component: Component::Text(value.into()),
    };
    let status = |id, value: &str| Node {
        id,
        component: Component::Status(value.into()),
    };
    let mut nodes = vec![
        Node {
            id: 0,
            component: Component::Column(Box::new([10, 20])),
        },
        group(10, GroupRole::Device, vec![11, 12, 2, 13]),
        group(11, GroupRole::Menu, vec![14, 1]),
        status(14, "Forward"),
        button(1, "count", true),
        group(12, GroupRole::Device, vec![15, 16, 17]),
        text(15, "📱"),
        status(16, "Local"),
        text(17, "Phone"),
        button(2, "other", true),
        group(
            13,
            GroupRole::Device,
            if malformed {
                vec![18, 19, 3, 4]
            } else {
                vec![18, 19, 3]
            },
        ),
        text(18, "💻"),
        status(19, "Remote"),
        button(3, "other", true),
        group(20, GroupRole::ItemList, vec![21]),
        group(21, GroupRole::Upload, vec![5, 22]),
        button(5, "count", true),
        text(22, "Choose an item"),
    ];
    if malformed {
        nodes.push(button(4, "count", true));
    }
    Tree { root: 0, nodes }
}

#[gpui::test]
fn direction_target_and_list_preserve_button_order_and_fallback(cx: &mut TestAppContext) {
    for malformed in [false, true] {
        let (handle, first) = open(cx);
        handle
            .update(cx, |view, _, cx| view.publish(pair(malformed), cx))
            .unwrap();
        draw(cx, handle);
        handle
            .update(cx, |_, w, _| assert!(first.is_focused(w)))
            .unwrap();
        let order = if malformed {
            vec![1, 2, 3, 4, 5]
        } else {
            vec![1, 2, 3, 5]
        };
        for (index, id) in order.iter().enumerate() {
            if index > 0 {
                handle.update(cx, |_, w, cx| w.focus_next(cx)).unwrap();
                draw(cx, handle);
            }
            key(cx, handle, true);
            key(cx, handle, false);
            handle
                .update(cx, |v, _, cx| {
                    assert_eq!(v.calls.last(), Some(id));
                    v.publish(pair(malformed), cx);
                })
                .unwrap();
            draw(cx, handle);
        }
        handle
            .update(cx, |v, w, _| {
                assert_eq!(v.calls, order);
                w.remove_window();
            })
            .unwrap();
    }
}
