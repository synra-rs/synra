//! Structural controls shared by the workspace and standalone plugin windows.
use super::{Button, Palette, column, row};
use gpui::{
    App, Div, ElementId, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*, px, rgb,
};

pub fn split_view() -> Div {
    row().items_stretch().min_h_0().flex_1().gap(px(16.))
}

pub fn action_bar() -> Div {
    row()
        .flex_none()
        .justify_end()
        .gap(px(super::metrics::ACTION_GAP))
}

impl Palette {
    pub fn panel(&self) -> Div {
        column()
            .min_h_0()
            .bg(rgb(self.surface))
            .border_1()
            .border_color(rgb(self.line))
            .rounded(px(super::metrics::PANEL_RADIUS))
    }

    pub fn section_heading(&self, text: impl Into<SharedString>) -> Div {
        self.text(text)
            .text_size(px(17.))
            .font_weight(FontWeight::SEMIBOLD)
    }

    pub fn setting(&self, label: &'static str, hint: impl Into<SharedString>) -> Div {
        let hint = hint.into();
        row().min_h(px(48.)).flex_wrap().gap(px(12.)).child(
            column()
                .flex_1()
                .min_w(px(156.))
                .gap(px(4.))
                .child(self.text(label).font_weight(FontWeight::MEDIUM))
                .when(!hint.is_empty(), |s| s.child(self.caption(hint))),
        )
    }

    pub fn option_row(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        selected: bool,
        enabled: bool,
    ) -> Stateful<Div> {
        row()
            .id(id)
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(selected)
            .size_full()
            .rounded(px(10.))
            .px(px(10.))
            .gap(px(10.))
            .when(enabled, |el| el.cursor_pointer())
            .when(selected, |el| {
                el.bg(rgb(self.selected)).aria_active_descendant()
            })
            .when(enabled && !selected, |el| {
                el.hover(|s| s.bg(rgb(self.row_hover)))
            })
    }

    pub fn icon_button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Div,
    ) -> Button {
        self.row_button(
            id,
            label,
            row().size(px(36.)).justify_center().child(icon),
            true,
        )
    }

    pub fn empty_state(&self, label: impl Into<SharedString>) -> Div {
        column()
            .min_h_0()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .p_3()
            .child(self.caption(label).text_center())
    }

    pub fn divider(&self) -> Div {
        div().flex_none().h(px(1.)).bg(rgb(self.line))
    }
}

/// Expansion belongs to the current window and object revision.
#[derive(IntoElement)]
pub struct Disclosure {
    pub id: String,
    pub label: &'static str,
    pub summary: String,
    pub content: Div,
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui = super::palette::current(cx);
        let expanded = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let open = *expanded.read(cx);
        let button = ui
            .row_button(
                self.id,
                format!("{} {}", self.label, self.summary),
                row()
                    .px_2()
                    .gap_2()
                    .h(px(42.))
                    .child(ui.text(self.label).font_weight(FontWeight::MEDIUM))
                    .child(div().flex_1())
                    .child(ui.caption(self.summary).min_w_0().truncate())
                    .child(ui.caption(if open { "⌄" } else { "›" }).text_size(px(18.))),
                true,
            )
            .aria_expanded(open)
            .on_click(move |_, _, cx| {
                expanded.update(cx, |v, cx| {
                    *v = !*v;
                    cx.notify();
                });
            });
        column()
            .flex_none()
            .child(button)
            .when(open, |el| el.child(self.content.mx_2().my_2()))
    }
}
