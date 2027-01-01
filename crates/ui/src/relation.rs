//! Presentation only. Callers own the meaning and interactivity of each part.
use super::{column, palette::Palette, row};
use gpui::{Div, FontWeight, SharedString, prelude::*, px, rgb};

impl Palette {
    pub fn endpoint(&self, art: Div, role: SharedString, name: SharedString) -> Div {
        column()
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
                    .bg(rgb(self.selected))
                    .child(art),
            )
            .child(self.caption(role).mt(px(4.)).max_w_full().truncate())
            .child(
                self.text(name)
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .max_w_full()
                    .truncate(),
            )
    }

    pub fn connector(&self, label: SharedString) -> Div {
        row()
            .flex_none()
            .w(px(64.))
            .h(px(52.))
            .mt(px(8.))
            .justify_center()
            .child(
                self.text(label)
                    .text_size(px(32.))
                    .text_color(rgb(self.lilac))
                    .max_w_full()
                    .truncate(),
            )
    }

    pub fn relation(
        &self,
        left: impl IntoElement,
        link: impl IntoElement,
        right: impl IntoElement,
    ) -> Div {
        row()
            .items_start()
            .w_full()
            .py(px(12.))
            .px(px(16.))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(self.line))
            .bg(rgb(self.surface))
            .child(left)
            .child(link)
            .child(right)
    }

    pub fn segment_bar(&self) -> Div {
        row()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(14.))
            .bg(rgb(self.selected))
    }

    pub fn segment(&self, label: SharedString, selected: bool) -> Div {
        row()
            .min_w_0()
            .flex_1()
            .h(px(38.))
            .justify_center()
            .rounded(px(10.))
            .when(selected, |el| el.bg(rgb(self.surface)))
            .child(
                self.text(label)
                    .font_weight(FontWeight::SEMIBOLD)
                    .max_w_full()
                    .truncate()
                    .text_color(rgb(if selected { self.lilac } else { self.muted })),
            )
    }
}
