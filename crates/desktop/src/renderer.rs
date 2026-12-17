//! Exhaustive mapping into the same controls used by the device screen.
use gpui::{App, Div, Window, prelude::*, px};
use synra_host::{Activation, ViewSession};
use synra_plugin_view::Component;
use synra_ui::{ButtonStyle, Tone, button, column, status, text};

pub fn content(
    session: &ViewSession,
    dispatch: impl Fn(Activation, &mut Window, &mut App) + 'static + Clone,
) -> Div {
    let root = column()
        .items_start()
        .gap(px(16.))
        .w_full()
        .overflow_hidden();
    let Some(view) = session.view() else {
        return root;
    };
    root.children(view.nodes().iter().map(|node| {
        let id = ("plugin-node", node.id);
        match &node.component {
            Component::Text(body) => text(body.clone()).id(id).into_any_element(),
            Component::Status(label) => status(label.clone(), Tone::Neutral)
                .id(id)
                .into_any_element(),
            Component::Button { label, .. } => match session.activation(node.id) {
                Some(event) => {
                    let dispatch = dispatch.clone();
                    button(id, label.clone(), ButtonStyle::Primary)
                        .on_click(move |_, w, cx| dispatch(event.clone(), w, cx))
                        .into_any_element()
                }
                None => button(id, label.clone(), ButtonStyle::Disabled).into_any_element(),
            },
        }
    }))
}
