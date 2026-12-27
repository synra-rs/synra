//! Exercise GPUI's actual key-down/key-up pairing over successive validated trees.
mod devices;
mod navigation;

use gpui::{
    AnyWindowHandle, Context, FocusHandle, Keystroke, TestAppContext, Window, WindowHandle,
    prelude::*,
};
use synra_host::{
    Language, ViewSession,
    view::{Component, Node, Tree},
};

use crate::renderer::{self, Editors};

struct Surface {
    root: FocusHandle,
    session: ViewSession,
    calls: Vec<u32>,
    scroll: gpui::ScrollHandle,
}

fn button(id: u32, binding: &str, enabled: bool) -> Node {
    Node {
        id,
        component: Component::Button {
            label: format!("action {id}").into(),
            enabled,
            binding: binding.into(),
        },
    }
}

fn layout(node: Node, moved: bool) -> Tree {
    let mut nodes = vec![node, button(2, "other", true)];
    let children = if moved {
        nodes.push(button(3, "other", true));
        nodes.push(Node {
            id: 4,
            component: Component::Grid {
                columns: 2,
                children: Box::new([3, 1]),
            },
        });
        vec![2, 4]
    } else {
        vec![1, 2]
    };
    nodes.push(Node {
        id: 0,
        component: Component::Column(children.into()),
    });
    Tree { root: 0, nodes }
}

impl Surface {
    fn publish(&mut self, tree: Tree, cx: &mut Context<Self>) {
        let ticket = self.session.begin_read();
        self.session
            .publish(ticket, tree.validate(&["count", "other"]))
            .unwrap();
        cx.notify();
    }
}

impl Render for Surface {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        synra_ui::column()
            .id("action-scroll")
            .w(gpui::px(360.))
            .h(gpui::px(140.))
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .track_focus(&self.root)
            .child(renderer::content(
                Language::English,
                &synra_ui::palette::DARK,
                renderer::Surface {
                    session: &self.session,
                    editors: &Editors::default(),
                    scroll: &self.scroll,
                },
                w,
                cx,
                move |action, _, cx| {
                    weak.update(cx, |this, cx| {
                        assert!(this.session.take_activation(&action).is_some());
                        this.calls.push(action.node());
                        cx.notify();
                    })
                    .unwrap();
                },
            ))
    }
}

type Handle = WindowHandle<Surface>;

fn draw(cx: &mut TestAppContext, handle: Handle) {
    cx.run_until_parked();
    AnyWindowHandle::from(handle)
        .update(cx, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
}

fn open(cx: &mut TestAppContext) -> (Handle, FocusHandle) {
    let handle = cx.add_window(|w, cx| {
        let root = cx.focus_handle();
        root.focus(w, cx);
        cx.on_focus_lost(w, |view: &mut Surface, w, cx| view.root.focus(w, cx))
            .detach();
        let mut view = Surface {
            root,
            session: ViewSession::default(),
            calls: Vec::new(),
            scroll: gpui::ScrollHandle::new(),
        };
        view.publish(layout(button(1, "count", true), false), cx);
        view
    });
    draw(cx, handle);
    handle.update(cx, |_, w, cx| w.focus_next(cx)).unwrap();
    draw(cx, handle);
    let focus = handle
        .update(cx, |v, w, cx| {
            assert!(!v.root.is_focused(w));
            w.focused(cx).unwrap()
        })
        .unwrap();
    (handle, focus)
}

fn key(cx: &mut TestAppContext, handle: Handle, down: bool) {
    AnyWindowHandle::from(handle)
        .update(cx, |_, w, cx| {
            let keystroke = Keystroke::parse("enter").unwrap();
            if down {
                w.dispatch_keystroke(keystroke, cx);
            } else {
                w.dispatch_event(
                    gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                    cx,
                );
            }
        })
        .unwrap();
}

#[gpui::test]
fn focus_survives_a_pending_click_label_change_and_grid_move(cx: &mut TestAppContext) {
    let (window, first) = open(cx);
    key(cx, window, true);
    key(cx, window, false);
    draw(cx, window);
    window
        .update(cx, |v, w, cx| {
            assert_eq!(v.calls, [1]);
            assert!(first.is_focused(w));
            let mut renamed = button(1, "count", true);
            if let Component::Button { label, .. } = &mut renamed.component {
                *label = "Count again".into();
            }
            v.publish(layout(renamed, false), cx);
        })
        .unwrap();
    draw(cx, window);
    window
        .update(cx, |v, w, cx| {
            assert!(first.is_focused(w));
            v.publish(layout(button(1, "count", true), true), cx);
        })
        .unwrap();
    draw(cx, window);
    window
        .update(cx, |_, w, _| assert!(first.is_focused(w)))
        .unwrap();
    key(cx, window, true);
    key(cx, window, false);
    window
        .update(cx, |v, w, _| {
            assert_eq!(v.calls, [1, 1]);
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn a_pending_action_cannot_fire_again_or_steal_focus_on_completion(cx: &mut TestAppContext) {
    let (window, first) = open(cx);
    key(cx, window, true);
    // A redraw alone must keep the original press valid.
    draw(cx, window);
    key(cx, window, false);
    draw(cx, window);
    key(cx, window, true);
    key(cx, window, false);
    window
        .update(cx, |v, w, cx| {
            assert_eq!(v.calls, [1]);
            assert!(first.is_focused(w));
            v.root.focus(w, cx);
        })
        .unwrap();
    draw(cx, window);
    window
        .update(cx, |v, _, cx| {
            v.publish(layout(button(1, "count", true), false), cx);
        })
        .unwrap();
    draw(cx, window);
    window
        .update(cx, |v, w, _| {
            assert!(v.root.is_focused(w));
            assert_eq!(v.calls, [1]);
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn held_enter_cannot_cross_a_publication_even_with_identical_buttons(cx: &mut TestAppContext) {
    let (window, first) = open(cx);
    key(cx, window, true);
    window
        .update(cx, |v, _, cx| {
            v.publish(layout(button(1, "count", true), false), cx)
        })
        .unwrap();
    draw(cx, window);
    key(cx, window, false);
    window
        .update(cx, |v, w, _| {
            assert!(first.is_focused(w));
            assert!(v.calls.is_empty());
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn rebind_disable_or_replace_releases_focus_without_selecting_a_neighbor(cx: &mut TestAppContext) {
    for replacement in [
        button(1, "other", true),
        button(1, "count", false),
        Node {
            id: 1,
            component: Component::Text("Done".into()),
        },
    ] {
        let (window, first) = open(cx);
        let old = first.downgrade();
        drop(first);
        key(cx, window, true);
        window
            .update(cx, |v, _, cx| v.publish(layout(replacement, false), cx))
            .unwrap();
        draw(cx, window);
        draw(cx, window);
        key(cx, window, false);
        window
            .update(cx, |v, w, _| {
                assert!(v.calls.is_empty());
                assert!(v.root.is_focused(w));
                assert!(old.upgrade().is_none());
                w.remove_window();
            })
            .unwrap();
        cx.run_until_parked();
    }
}
