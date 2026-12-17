//! Exhaustive mapping into the same controls used by the device screen.
use gpui::{AnyElement, App, Div, Window, div, prelude::*, px};
use synra_host::view::{Component, View};
use synra_host::{Activation, ViewSession};
use synra_ui::{ButtonStyle, Tone, button, column, status, text};

pub fn content(
    session: &ViewSession,
    dispatch: impl Fn(Activation, &mut Window, &mut App) + 'static + Clone,
) -> Div {
    let root = div().w_full().overflow_hidden();
    let Some(view) = session.view() else {
        return root;
    };
    root.children(render_node(session, view, view.root(), &dispatch))
}

// Only validated trees can enter this traversal. Core bounds nesting to 24 levels.
fn render_node(
    session: &ViewSession,
    view: &View,
    node: u32,
    dispatch: &(impl Fn(Activation, &mut Window, &mut App) + 'static + Clone),
) -> Option<AnyElement> {
    let id = ("plugin-node", node);
    Some(match view.component(node)? {
        Component::Column(children) => column()
            .id(id)
            .items_start()
            .gap(px(16.))
            .w_full()
            .children(
                children
                    .iter()
                    .filter_map(|&child| render_node(session, view, child, dispatch)),
            )
            .into_any_element(),
        Component::Text(body) => text(body.clone()).id(id).into_any_element(),
        Component::Status(label) => status(label.clone(), Tone::Neutral)
            .id(id)
            .into_any_element(),
        control @ (Component::Button { .. } | Component::SelectFile { .. }) => {
            let label = if let Component::Button { label, .. } = control {
                label.clone()
            } else {
                "选择文件…".into()
            };
            if let Some(event) = session.activation(node) {
                let dispatch = dispatch.clone();
                button(id, label, ButtonStyle::Primary)
                    .on_click(move |_, w, cx| dispatch(event.clone(), w, cx))
                    .into_any_element()
            } else {
                button(id, label, ButtonStyle::Disabled).into_any_element()
            }
        }
    })
}
