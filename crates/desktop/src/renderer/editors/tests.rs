//! Exercise the real renderer with validated, replaceable full trees.
mod keyboard;

use super::*;
use gpui::{AnyWindowHandle, Context, ScrollHandle, TestAppContext, prelude::*, px};
use synra_host::{
    Language, PublicationError, ViewSession,
    view::{InvalidView, MAX_EDITORS, Node, Tree},
};

fn fields(first: u32, count: usize, binding: &str) -> Tree {
    let ids = (first..first + count as u32).collect::<Vec<_>>();
    let mut nodes = ids
        .iter()
        .map(|&id| Node {
            id,
            component: Component::EditText {
                label: "草稿".into(),
                binding: binding.into(),
                max_bytes: 256,
            },
        })
        .collect::<Vec<_>>();
    nodes.push(Node {
        id: 0,
        component: Component::Column(ids.into_boxed_slice()),
    });
    Tree { root: 0, nodes }
}

#[derive(Default)]
struct Surface {
    session: ViewSession,
    editors: Editors,
    scroll: ScrollHandle,
}

impl Surface {
    fn replace(&mut self, tree: Tree, cx: &mut Context<Self>) -> Result<(), PublicationError> {
        let ticket = self.session.begin_read();
        let result = self
            .session
            .publish(ticket, tree.validate(&["send", "save"]));
        if let Some(view) = self.session.view() {
            self.editors.reconcile_view(view, cx);
        }
        cx.notify();
        result
    }
}

impl Render for Surface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        synra_ui::column()
            .id("plugin-scroll")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .w(px(360.))
            .h(px(140.))
            .child(crate::renderer::content(
                Language::Chinese,
                &synra_ui::palette::DARK,
                crate::renderer::Surface {
                    session: &self.session,
                    editors: &self.editors,
                    scroll: &self.scroll,
                },
                window,
                cx,
                |_, _, _| panic!("rendering dispatched a guest action"),
            ))
    }
}

#[gpui::test]
fn scrolling_preserves_a_draft_but_rebinding_and_invalid_trees_cannot_reuse_it(
    cx: &mut TestAppContext,
) {
    let window = cx.add_window(|_, _| Surface::default());
    let draw = |cx: &mut TestAppContext| {
        AnyWindowHandle::from(window)
            .update(cx, |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        cx.run_until_parked();
    };
    let (field, old) = window
        .update(cx, |surface, _, cx| {
            surface.replace(fields(1, MAX_EDITORS, "send"), cx).unwrap();
            let first = surface.editors.get(1).unwrap();
            first.update(cx, |input, cx| input.reset_entry("未提交", cx));
            (first.downgrade(), surface.session.activation(1).unwrap())
        })
        .unwrap();
    draw(cx);
    window
        .update(cx, |surface, _, _| surface.scroll.scroll_to_bottom())
        .unwrap();
    draw(cx);
    window
        .update(cx, |surface, _, cx| {
            assert!(surface.scroll.offset().y < -px(140.));
            surface.replace(fields(1, MAX_EDITORS, "send"), cx).unwrap();
            assert!(!surface.session.accepts(&old));
            assert_eq!(
                surface.editors.get(1).unwrap().read(cx).draft(),
                Some("未提交")
            );
            assert!(field.upgrade().is_some());
            surface.scroll.set_offset(Default::default());
        })
        .unwrap();
    draw(cx);
    window
        .update(cx, |surface, _, cx| {
            assert_eq!(surface.scroll.offset().y, px(0.));
            let old = surface.session.activation(1).unwrap();
            surface.replace(fields(1, MAX_EDITORS, "save"), cx).unwrap();
            assert!(!surface.session.accepts(&old));
            assert!(surface.editors.get(1).unwrap().read(cx).draft().is_none());
            let current = surface.session.activation(1).unwrap();
            let first = surface.editors.get(1).unwrap().entity_id();
            let result = surface.replace(fields(100, MAX_EDITORS + 1, "send"), cx);
            assert_eq!(
                result,
                Err(PublicationError::Invalid(InvalidView::EditorBudget))
            );
            assert_eq!(surface.editors.0.len(), MAX_EDITORS);
            assert_eq!(surface.editors.get(1).unwrap().entity_id(), first);
            assert!(surface.editors.get(100).is_none());
            assert!(!surface.session.accepts(&current));
            assert!(surface.session.activation(1).is_none());
        })
        .unwrap();
    draw(cx);
    assert!(field.upgrade().is_none());
    window.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn rotating_ids_and_closing_fifty_windows_releases_all_fields(cx: &mut TestAppContext) {
    let baseline = cx.read(|app| app.leak_detector_snapshot());
    for _ in 0..50 {
        let window = cx.add_window(|_, _| Surface::default());
        let mut previous: Vec<gpui::WeakEntity<TextField>> = Vec::new();
        for pass in 0..5 {
            let current = window
                .update(cx, |surface, _, cx| {
                    let first = 1 + pass * MAX_EDITORS as u32;
                    surface
                        .replace(fields(first, MAX_EDITORS, "send"), cx)
                        .unwrap();
                    assert_eq!(surface.editors.0.len(), MAX_EDITORS);
                    surface
                        .editors
                        .0
                        .values()
                        .map(|(_, field)| field.downgrade())
                        .collect::<Vec<_>>()
                })
                .unwrap();
            cx.run_until_parked();
            for field in previous {
                assert!(field.upgrade().is_none());
            }
            previous = current;
        }
        window.update(cx, |_, w, _| w.remove_window()).unwrap();
        cx.run_until_parked();
        assert!(previous.iter().all(|field| field.upgrade().is_none()));
        cx.read(|app| {
            assert!(app.windows().is_empty());
            app.assert_no_new_leaks(&baseline);
        });
    }
}
