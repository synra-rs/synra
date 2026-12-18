//! Exhaustive mapping into the same controls used by the device screen.
mod editors;
pub(crate) use editors::Editors;
use gpui::{AnyElement, App, Div, Window, div, prelude::*, px};
use synra_host::view::{Component, View};
use synra_host::{Activation, ViewSession};
use synra_ui::{ButtonStyle, Tone, column, palette::Palette, row};

pub fn content(
    lang: synra_host::Language,
    ui: &Palette,
    session: &ViewSession,
    editors: &Editors,
    dispatch: impl Fn(Activation, &mut Window, &mut App) + 'static + Clone,
) -> Div {
    let root = div().w_full().overflow_hidden();
    let Some(view) = session.view() else {
        return root;
    };
    root.children(render_node(
        lang,
        ui,
        session,
        editors,
        view,
        view.root(),
        &dispatch,
    ))
}

// Only validated trees can enter this traversal. Core bounds nesting to 24 levels.
fn render_node(
    lang: synra_host::Language,
    ui: &Palette,
    session: &ViewSession,
    editors: &Editors,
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
            .children(children.iter().filter_map(|&child| {
                render_node(lang, ui, session, editors, view, child, dispatch)
            }))
            .into_any_element(),
        Component::Grid { columns, children } => {
            let width = usize::from(*columns);
            let mut grid = column().id(id).w_full().gap(px(8.));
            for cells in children.chunks(width) {
                let mut line = row().w_full().gap(px(8.));
                for index in 0..width {
                    let mut cell = column().min_w_0().flex_1();
                    if let Some(child) = cells.get(index) {
                        cell = cell.children(render_node(
                            lang, ui, session, editors, view, *child, dispatch,
                        ));
                    }
                    line = line.child(cell);
                }
                grid = grid.child(line);
            }
            grid.into_any_element()
        }
        Component::Text(body) => ui.text(body.clone()).id(id).into_any_element(),
        Component::Status(label) => ui
            .status(label.clone(), Tone::Neutral)
            .id(id)
            .into_any_element(),
        Component::GestureSurface { .. } => ui
            .status(
                lang.text("请在手机上使用触摸区域", "Use the touch area on your phone"),
                Tone::Neutral,
            )
            .id(id)
            .into_any_element(),
        Component::EditText { label, .. } => {
            let field = editors.get(node)?.clone();
            let mut form = column()
                .id(id)
                .w_full()
                .items_start()
                .gap(px(8.))
                .child(ui.text(label.clone()))
                .child(field);
            if let Some(event) = session.activation(node) {
                let dispatch = dispatch.clone();
                form = form.child(
                    ui.button(
                        ("submit-text", node),
                        lang.text("提交给插件", "Submit to plugin"),
                        ButtonStyle::Primary,
                    )
                    .on_click(move |_, w, cx| dispatch(event.clone(), w, cx)),
                );
            }
            form.into_any_element()
        }
        control @ (Component::Button { .. } | Component::SelectFile { .. }) => {
            let label = if let Component::Button { label, .. } = control {
                label.clone()
            } else {
                lang.text("选择文件…", "Choose file…").into()
            };
            if let Some(event) = session.activation(node) {
                let dispatch = dispatch.clone();
                ui.button(id, label, ButtonStyle::Primary)
                    .on_click(move |_, w, cx| dispatch(event.clone(), w, cx))
                    .into_any_element()
            } else {
                ui.button(id, label, ButtonStyle::Disabled)
                    .into_any_element()
            }
        }
    })
}
