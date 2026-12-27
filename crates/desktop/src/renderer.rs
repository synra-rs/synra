//! Exhaustive mapping into the same controls used by the device screen.
mod action;
mod devices;
mod editors;
mod rows;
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
        if let Some(pair) = self.device_pair(node, window, cx) {
            return Some(pair);
        }
        if let Some(list) = self.action_list(node, window, cx) {
            return Some(list);
        }
        Some(match self.view.component(node)? {
            Component::Navigation { .. } => return None,
            Component::Feedback(label) => ui
                .caption(label.clone())
                .text_color(gpui::rgb(ui.primary))
                .into_any_element(),
            Component::Progress(value) => row()
                .id(id)
                .w_full()
                .gap(px(8.))
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .h(px(5.))
                        .rounded(px(3.))
                        .bg(gpui::rgb(ui.line))
                        .child(
                            div()
                                .h_full()
                                .rounded(px(3.))
                                .bg(gpui::rgb(ui.primary))
                                .w(gpui::relative(f32::from(*value) / 100.)),
                        ),
                )
                .child(ui.caption(format!("{value}%")))
                .into_any_element(),
            Component::Group { children, .. }
                if self.session.role(node) == Some(ViewRole::Section)
                    && children.first().is_some_and(|id| {
                        matches!(self.view.component(*id), Some(Component::Text(_)))
                    }) =>
            {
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
            Component::Group { children, .. }
                if self.session.role(node) == Some(ViewRole::ItemList) =>
            {
                column()
                    .id(id)
                    .w_full()
                    .rounded(px(12.))
                    .bg(gpui::rgb(ui.surface))
                    .border_1()
                    .border_color(gpui::rgb(ui.line))
                    .children(children.iter().enumerate().filter_map(|(index, child)| {
                        let item = self.node(*child, window, cx)?;
                        Some(
                            column()
                                .w_full()
                                .p(px(14.))
                                .when(index > 0, |line| {
                                    line.border_t_1().border_color(gpui::rgb(ui.line))
                                })
                                .child(item),
                        )
                    }))
                    .into_any_element()
            }
            Component::Group { children, .. }
                if self.session.role(node) == Some(ViewRole::Action)
                    && children.len() >= 2
                    && matches!(self.view.component(children[0]), Some(Component::Text(_)))
                    && matches!(self.view.component(children[1]), Some(Component::Status(_))) =>
            {
                let mut details = column().min_w_0().flex_1().gap(px(4.));
                let mut line = row().id(id).w_full().items_center().gap(px(12.));
                let mut actions = Vec::new();
                for &child in children {
                    match self.view.component(child)? {
                        Component::Text(body) => {
                            details = details.child(ui.text(body.clone()).truncate())
                        }
                        Component::Status(label) => {
                            details = details.child(ui.caption(label.clone()))
                        }
                        Component::Button { .. } => actions.extend(self.node(child, window, cx)),
                        _ => details = details.children(self.node(child, window, cx)),
                    }
                }
                line = line.child(details).children(actions);
                line.into_any_element()
            }
            Component::Group { children, .. }
                if self.session.role(node) == Some(ViewRole::Menu) =>
            {
                column()
                    .id(id)
                    .items_start()
                    .gap(px(10.))
                    .p(px(14.))
                    .w_full()
                    .rounded(px(12.))
                    .bg(gpui::rgb(ui.surface))
                    .children(
                        children
                            .iter()
                            .filter_map(|&child| self.node(child, window, cx)),
                    )
                    .into_any_element()
            }
            Component::Group { children, .. } | Component::Column(children) => column()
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
