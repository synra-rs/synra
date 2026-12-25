//! Exhaustive mapping into the same controls used by the device screen.
mod action;
mod editors;
mod updates;
use crate::viewport;
pub(crate) use editors::Editors;
use gpui::{AnyElement, App, Div, Focusable, Window, div, prelude::*, px};
use synra_host::view::{Component, View};
use synra_host::{Activation, Language, ViewRole, ViewSession};
use synra_ui::{Tone, column, palette::Palette, row};
pub(crate) use updates::observe;

pub(crate) struct Surface<'a> {
    pub session: &'a ViewSession,
    pub editors: &'a Editors,
    pub scroll: &'a gpui::ScrollHandle,
}

pub(crate) fn content(
    lang: Language,
    ui: &Palette,
    surface: Surface<'_>,
    window: &mut Window,
    cx: &App,
    dispatch: impl Fn(Activation, &mut Window, &mut App) + 'static + Clone,
) -> Div {
    let Surface {
        session,
        editors,
        scroll,
    } = surface;
    // The guest lives in a flex column. Keep its natural height so that the
    // outer viewport can scroll instead of clipping content to one screen.
    let root = div().w_full().flex_shrink_0().overflow_hidden();
    let Some(view) = session.view() else {
        return root;
    };
    let renderer = Renderer {
        lang,
        ui,
        session,
        editors,
        reveal: viewport::focus_changed(window, cx).then_some(scroll),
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
    reveal: Option<&'a gpui::ScrollHandle>,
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
            Component::Column(children) if self.session.role(node) == Some(ViewRole::Section) => {
                let (&heading, content) = children.split_first()?;
                let Component::Text(title) = self.view.component(heading)? else {
                    return None;
                };
                column()
                    .id(id)
                    .w_full()
                    .gap(px(10.))
                    .p(px(16.))
                    .rounded(px(14.))
                    .bg(gpui::rgb(ui.surface))
                    .border_1()
                    .border_color(gpui::rgb(ui.line))
                    .child(
                        ui.text(title.clone())
                            .text_size(px(17.))
                            .font_weight(gpui::FontWeight::SEMIBOLD),
                    )
                    .children(content.iter().filter_map(|&child| {
                        match self.view.component(child)? {
                            Component::Status(label) => Some(
                                ui.caption(label.clone())
                                    .text_color(gpui::rgb(ui.primary))
                                    .mt(px(4.))
                                    .into_any_element(),
                            ),
                            _ => self.node(child, window, cx),
                        }
                    }))
                    .into_any_element()
            }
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
                let mut form = column();
                if let Some(scroll) = self.reveal
                    && field.focus_handle(cx).is_focused(window)
                {
                    let scroll = scroll.clone();
                    form = form.on_children_prepainted(move |children, window, cx| {
                        // Label, editor, optional submit button.
                        if let Some(bounds) = children.get(1) {
                            viewport::reveal(&scroll, *bounds, window, cx);
                        }
                    });
                }
                let mut form = form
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
            control @ (Component::Button { .. }
            | Component::RequestFile { .. }
            | Component::SelectFile { .. }) => {
                let label = if let Component::Button { label, .. }
                | Component::RequestFile { label, .. } = control
                {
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
