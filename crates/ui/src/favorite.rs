use crate::{Button, palette::Palette, row};
use gpui::{ElementId, SharedString, div, prelude::*, px, rgb};

impl Palette {
    pub fn favorite(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        pinned: bool,
    ) -> Button {
        let star = div()
            .font_family("Segoe UI Symbol")
            .text_size(px(23.))
            .text_color(rgb(if pinned { 0xffb800 } else { self.muted }))
            .child(if pinned { "★" } else { "☆" });
        self.row_button(
            id,
            label,
            row().size(px(36.)).justify_center().child(star),
            true,
        )
        .aria_selected(pinned)
    }
}
