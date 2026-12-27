//! A device relation consists of two summaries, a connector and an optional
//! two-option menu. All content and actions are supplied by the guest.
use super::{Component, Renderer, ViewRole};
use gpui::{AnyElement, App, Div, FontWeight, SharedString, Window, prelude::*, px, rgb};
use synra_host::Activation;
use synra_ui::{column, row};

impl<F: Fn(Activation, &mut Window, &mut App) + 'static + Clone> Renderer<'_, F> {
    fn group_children(&self, id: u32, role: ViewRole) -> Option<&[u32]> {
        let Component::Group { children, .. } = self.view.component(id)? else {
            return None;
        };
        (self.session.role(id) == Some(role)).then_some(children)
    }

    fn device_label(&self, id: u32) -> Option<SharedString> {
        match self.view.component(id)? {
            Component::Text(text) | Component::Button { label: text, .. } => {
                Some(text.clone().into())
            }
            _ => None,
        }
    }

    fn endpoint(&self, id: u32) -> Option<(u32, SharedString, Div)> {
        let &[icon, role, title] = self.group_children(id, ViewRole::Device)? else {
            return None;
        };
        let Component::Text(mark) = self.view.component(icon)? else {
            return None;
        };
        let Component::Status(label) = self.view.component(role)? else {
            return None;
        };
        let ui = self.ui;
        let name = self.device_label(title)?;
        let art = match mark.as_ref() {
            "📱" => crate::art::hardware(ui, "android", false),
            "💻" => crate::art::hardware(ui, "desktop", false),
            _ => ui
                .text(mark.clone())
                .max_w_full()
                .truncate()
                .text_size(px(24.)),
        };
        let body = column()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.))
            .p(px(8.))
            .child(
                row()
                    .size(px(52.))
                    .justify_center()
                    .rounded(px(15.))
                    .bg(rgb(ui.selected))
                    .child(art),
            )
            .child(ui.caption(label.clone()).mt(px(4.)).max_w_full().truncate())
            .child(
                ui.text(name.clone())
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .max_w_full()
                    .truncate(),
            );
        Some((title, name, body))
    }

    fn segments(&self, menu: u32, window: &mut Window, cx: &App) -> Option<Div> {
        let ui = self.ui;
        let tabs = self.group_children(menu, ViewRole::Menu)?;
        if tabs.len() != 2
            || tabs
                .iter()
                .filter(|&&id| matches!(self.view.component(id), Some(Component::Status(_))))
                .count()
                != 1
        {
            return None;
        }
        let mut bar = row()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(14.))
            .bg(rgb(ui.selected));
        for &id in tabs {
            let (text, selected) = match self.view.component(id)? {
                Component::Status(label) => (label, true),
                Component::Button { label, .. } => (label, false),
                _ => return None,
            };
            let pill = row()
                .min_w_0()
                .flex_1()
                .h(px(38.))
                .justify_center()
                .rounded(px(10.))
                .when(selected, |el| el.bg(rgb(ui.surface)))
                .child(
                    ui.text(text.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .max_w_full()
                        .truncate()
                        .text_color(rgb(if selected { ui.lilac } else { ui.muted })),
                );
            bar = bar.child(self.quiet_control(id, text.clone().into(), pill, window, cx)?);
        }
        Some(bar)
    }

    pub(super) fn device_pair(&self, id: u32, window: &mut Window, cx: &App) -> Option<AnyElement> {
        let children = self.group_children(id, ViewRole::Device)?;
        let ui = self.ui;
        let mut stack = column().id(("plugin-node", id)).w_full().gap(px(16.));
        let (menu, left, connector, right) = match *children {
            [menu, left, link, right] => (Some(menu), left, link, right),
            [left, link, right] => (None, left, link, right),
            _ => return None,
        };
        let label = self.device_label(connector)?;
        // Validate both endpoints before registering any buttons. If the shape
        // differs, the ordinary group renderer owns all focus state.
        let (l_id, l_label, l_body) = self.endpoint(left)?;
        let (r_id, r_label, r_body) = self.endpoint(right)?;
        if let Some(menu) = menu {
            stack = stack.child(self.segments(menu, window, cx)?);
        }
        let left = self.quiet_control(l_id, l_label, l_body, window, cx)?;
        let middle = row()
            .flex_none()
            .w(px(64.))
            .h(px(52.))
            .mt(px(8.))
            .justify_center()
            .child(
                ui.text(label.clone())
                    .text_size(px(32.))
                    .text_color(rgb(ui.lilac))
                    .max_w_full()
                    .truncate(),
            );
        let middle = self.quiet_control(connector, label, middle, window, cx)?;
        let right = self.quiet_control(r_id, r_label, r_body, window, cx)?;
        let pair = row()
            .items_start()
            .w_full()
            .py(px(12.))
            .px(px(16.))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(ui.line))
            .bg(rgb(ui.surface))
            .child(left)
            .child(middle)
            .child(right);
        Some(stack.child(pair).into_any_element())
    }
}
