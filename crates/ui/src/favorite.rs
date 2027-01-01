use crate::{Button, palette::Palette};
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
            .text_color(rgb(if pinned {
                if self.surface == super::palette::LIGHT.surface {
                    0x9a6500
                } else {
                    0xffb800
                }
            } else {
                self.muted
            }))
            .child(if pinned { "★" } else { "☆" });
        self.icon_button(id, label, star).aria_selected(pinned)
    }
}
