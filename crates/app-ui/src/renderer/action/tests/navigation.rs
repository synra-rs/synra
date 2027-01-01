//! Real focus navigation in a clipped column and across a recipient change.
use super::*;

#[gpui::test]
fn tab_reveals_a_grid_row_and_shift_tab_returns_to_the_top(cx: &mut TestAppContext) {
    let (window, first) = open(cx);
    window
        .update(cx, |view, _, cx| {
            let mut nodes = (1..=16)
                .map(|id| button(id, "count", true))
                .collect::<Vec<_>>();
            nodes.push(Node {
                id: 0,
                component: Component::Grid {
                    columns: 2,
                    children: (1..=16).collect::<Vec<_>>().into_boxed_slice(),
                },
            });
            view.publish(Tree { root: 0, nodes }, cx);
        })
        .unwrap();
    draw(cx, window);
    window
        .update(cx, |_, w, _| assert!(first.is_focused(w)))
        .unwrap();
    for _ in 0..15 {
        window.update(cx, |_, w, cx| w.focus_next(cx)).unwrap();
        draw(cx, window);
    }
    window
        .update(cx, |view, _, _| {
            assert!(view.scroll.max_offset().y > gpui::px(100.));
            assert_eq!(view.scroll.offset().y, -view.scroll.max_offset().y);
            assert!(view.calls.is_empty());
        })
        .unwrap();
    for _ in 0..15 {
        window.update(cx, |_, w, cx| w.focus_prev(cx)).unwrap();
        draw(cx, window);
    }
    window
        .update(cx, |view, w, _| {
            assert!(first.is_focused(w));
            assert_eq!(view.scroll.offset().y, gpui::px(0.));
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn file_focus_survives_a_read_but_never_moves_to_a_different_peer(cx: &mut TestAppContext) {
    let (window, first) = open(cx);
    drop(first);
    let picker = |target| {
        layout(
            Node {
                id: 1,
                component: Component::SelectFile {
                    binding: "count".into(),
                    target,
                },
            },
            false,
        )
    };
    let target = synra_host::DeviceId::new();
    window
        .update(cx, |v, _, cx| v.publish(picker(target), cx))
        .unwrap();
    draw(cx, window);
    draw(cx, window);
    window
        .update(cx, |v, w, cx| {
            assert!(v.root.is_focused(w));
            w.focus_next(cx);
        })
        .unwrap();
    draw(cx, window);
    let focus = window
        .update(cx, |v, w, cx| {
            assert!(!v.root.is_focused(w));
            w.focused(cx).unwrap().downgrade()
        })
        .unwrap();
    key(cx, window, true);
    window
        .update(cx, |v, _, cx| v.publish(picker(target), cx))
        .unwrap();
    draw(cx, window);
    key(cx, window, false);
    window
        .update(cx, |v, w, cx| {
            assert!(focus.upgrade().unwrap().is_focused(w));
            assert!(v.calls.is_empty());
            v.publish(picker(synra_host::DeviceId::new()), cx);
        })
        .unwrap();
    draw(cx, window);
    draw(cx, window);
    window
        .update(cx, |v, w, _| {
            assert!(focus.upgrade().is_none());
            assert!(v.root.is_focused(w));
            assert!(v.calls.is_empty());
            w.remove_window();
        })
        .unwrap();
}
