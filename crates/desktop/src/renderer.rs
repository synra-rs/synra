//! Exhaustive mapping into the same controls used by the device screen.
mod action;
mod editors;
mod updates;
pub(crate) use editors::Editors;
use gpui::{AnyElement, App, Div, Window, div, prelude::*, px};
use synra_host::view::{Component, View};
use synra_host::{Activation, Language, ViewSession};
use synra_ui::{Tone, column, palette::Palette, row};
pub(crate) use updates::observe;

pub fn content(
    lang: Language,
    ui: &Palette,
    session: &ViewSession,
    editors: &Editors,
    window: &mut Window,
    cx: &App,
    dispatch: impl Fn(Activation, &mut Window, &mut App) + 'static + Clone,
) -> Div {
    let root = div().w_full().overflow_hidden();
    let Some(view) = session.view() else {
        return root;
    };
    let renderer = Renderer {
        lang,
        ui,
        session,
        editors,
        view,
        dispatch,
    };
    root.children(renderer.node(view.root(), window, cx))
}

struct Renderer<'a, F> {
    lang: Language,
    ui: &'a Palette,
    session: &'a ViewSession,
    editors: &'a Editors,
    view: &'a View,
    dispatch: F,
}

impl<F: Fn(Activation, &mut Window, &mut App) + 'static + Clone> Renderer<'_, F> {
    // Core bounds nesting to 24 levels and rejects duplicate node IDs.
    fn node(&self, node: u32, window: &mut Window, cx: &App) -> Option<AnyElement> {
        let ui = self.ui;
        let lang = self.lang;
        let id = ("plugin-node", node);
        Some(match self.view.component(node)? {
            Component::Column(children) => column()
                .id(id)
                .items_start()
                .gap(px(16.))
                .w_full()
                .children(
                    children
                        .iter()
                        .filter_map(|&child| self.node(child, window, cx)),
                )
                .into_any_element(),
            Component::Grid { columns, children } => {
                let width = usize::from(*columns);
                let mut grid = column().id(id).w_full().gap(px(8.));
                for cells in children.chunks(width) {
                    let mut line = row().w_full().gap(px(8.));
                    for index in 0..width {
                        let mut cell = column().min_w_0().flex_1();
                        if let Some(child) = cells.get(index) {
                            cell = cell.children(self.node(*child, window, cx));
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
            control @ Component::EditText { label, .. } => {
                let field = self.editors.get(node)?.clone();
                let mut form = column()
                    .id(id)
                    .w_full()
                    .items_start()
                    .gap(px(8.))
                    .child(ui.text(label.clone()))
                    .child(field);
                if let Some(event) = self.session.activation(node) {
                    form = form.child(self.button(
                        node,
                        control,
                        lang.text("提交给插件", "Submit to plugin").into(),
                        Some(event),
                        window,
                        cx,
                    ));
                }
                form.into_any_element()
            }
            control @ (Component::Button { .. } | Component::SelectFile { .. }) => {
                let label = if let Component::Button { label, .. } = control {
                    label.clone()
                } else {
                    lang.text("选择文件…", "Choose file…").into()
                };
                self.button(
                    node,
                    control,
                    label.into(),
                    self.session.activation(node),
                    window,
                    cx,
                )
                .into_any_element()
            }
        })
    }
}
