//! Present lists of typed actions with the same activation and focus rules as buttons.
use super::{Component, Renderer, ViewRole};
use gpui::{AnyElement, App, FontWeight, SharedString, Window, prelude::*, px, rgb};
use synra_host::Activation;
use synra_ui::{column, row};

fn glyph(role: ViewRole) -> Option<&'static [u8]> {
    Some(match role {
        ViewRole::Copy => include_bytes!("../../assets/icons/copy.svg"),
        ViewRole::Paste => include_bytes!("../../assets/icons/paste.svg"),
        ViewRole::Upload => include_bytes!("../../assets/icons/file-up.svg"),
        ViewRole::Download => include_bytes!("../../assets/icons/file-down.svg"),
        _ => return None,
    })
}

impl<F: Fn(Activation, &mut Window, &mut App) + 'static + Clone> Renderer<'_, F> {
    /// A leading button makes the title and its metadata one tap target.
    /// Secondary controls stay outside it and keep their own focus handles.
    pub(super) fn action_row(&self, id: u32, window: &mut Window, cx: &App) -> Option<AnyElement> {
        if self.session.role(id) != Some(ViewRole::Action) {
            return None;
        }
        let Component::Group { children, .. } = self.view.component(id)? else {
            return None;
        };
        let &[main, status, ref extras @ ..] = children.as_ref() else {
            return None;
        };
        let title = match self.view.component(main)? {
            Component::Button { label, .. } | Component::Text(label) => label.clone(),
            _ => return None,
        };
        let Component::Status(label) = self.view.component(status)? else {
            return None;
        };
        let ui = self.ui;
        let mut details = column()
            .min_w_0()
            .w_full()
            .gap(px(4.))
            .child(
                ui.text(title.clone())
                    .truncate()
                    .when(self.session.activation(main).is_some(), |el| {
                        el.text_color(rgb(ui.primary))
                    }),
            )
            .child(ui.caption(label.clone()));
        let mut actions = Vec::new();
        for &child in extras {
            match self.view.component(child)? {
                Component::Button { .. } => actions.extend(self.node(child, window, cx)),
                Component::Text(text) => details = details.child(ui.text(text.clone()).truncate()),
                Component::Status(text) => details = details.child(ui.caption(text.clone())),
                _ => details = details.children(self.node(child, window, cx)),
            }
        }
        let primary = self.quiet_control(main, title.into(), details, window, cx)?;
        Some(
            row()
                .id(("plugin-node", id))
                .w_full()
                .items_center()
                .gap(px(12.))
                .child(column().min_w_0().flex_1().child(primary))
                .children(actions)
                .into_any_element(),
        )
    }

    pub(super) fn action_list(&self, id: u32, window: &mut Window, cx: &App) -> Option<AnyElement> {
        if self.session.role(id) != Some(ViewRole::ItemList) {
            return None;
        }
        let Component::Group { children, .. } = self.view.component(id)? else {
            return None;
        };
        // Check the whole shape before allocating per-control state. Mixed lists
        // must fall back without rendering the first row twice.
        let rows = children
            .iter()
            .map(|&child| {
                let icon = glyph(self.session.role(child)?)?;
                let Component::Group { children, .. } = self.view.component(child)? else {
                    return None;
                };
                let &[main, detail, ref extra @ ..] = children.as_ref() else {
                    return None;
                };
                let title: SharedString = match self.view.component(main)? {
                    Component::Button { label, .. }
                    | Component::RequestFile { label, .. }
                    | Component::Text(label) => label.clone().into(),
                    Component::SelectFile { .. } => self.lang.text("发送文件", "Send file").into(),
                    _ => return None,
                };
                let (description, feedback) = match self.view.component(detail)? {
                    Component::Text(value) => (value, false),
                    Component::Feedback(value) => (value, true),
                    _ => return None,
                };
                Some((main, title, description, feedback, icon, extra))
            })
            .collect::<Option<Vec<_>>>()?;
        let ui = self.ui;
        let mut list = column()
            .id(("plugin-node", id))
            .w_full()
            .border_1()
            .border_color(rgb(ui.line))
            .rounded(px(16.))
            .bg(rgb(ui.surface));
        for (index, (main, title, detail, feedback, icon, extras)) in rows.into_iter().enumerate() {
            let tile = row()
                .size(px(42.))
                .flex_none()
                .justify_center()
                .rounded(px(12.))
                .bg(rgb(ui.selected))
                .child(
                    gpui::svg()
                        .data(icon)
                        .size(px(23.))
                        .text_color(rgb(ui.lilac)),
                );
            let labels = column()
                .min_w_0()
                .flex_1()
                .gap(px(3.))
                .child(ui.text(title.clone()).font_weight(FontWeight::SEMIBOLD))
                .child(
                    ui.caption(detail.clone())
                        .when(feedback, |el| el.text_color(rgb(ui.primary))),
                );
            let body = row()
                .w_full()
                .gap(px(14.))
                .px(px(16.))
                .py(px(13.))
                .child(tile)
                .child(labels)
                .when(self.session.activation(main).is_some(), |el| {
                    el.child(crate::art::Icon::Forward.draw(18., ui.muted))
                });
            let item = self.quiet_control(main, title, body, window, cx)?;
            let mut cell = column()
                .w_full()
                .when(index > 0, |el| el.border_t_1().border_color(rgb(ui.line)))
                .child(item);
            if !extras.is_empty() {
                cell = cell.child(
                    column()
                        .w_full()
                        .px(px(16.))
                        .pb(px(12.))
                        .gap(px(8.))
                        .items_start()
                        .children(extras.iter().filter_map(|&id| self.node(id, window, cx))),
                );
            }
            list = list.child(cell);
        }
        Some(list.into_any_element())
    }
}
