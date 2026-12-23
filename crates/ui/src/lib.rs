//! Shared visual language. Plugin authors never receive these GPUI handles.
mod input;
pub mod palette;

use gpui::{Div, ElementId, Role, SharedString, Stateful, div, prelude::*, px, rgb};
pub use input::{InputMessages, QueryChanged, TextField};
use palette::*;

pub fn row() -> Div {
    div().flex().items_center()
}

pub fn column() -> Div {
    div().flex().flex_col()
}

#[derive(Clone, Copy)]
pub enum Tone {
    Neutral,
    Accent,
    Good,
    Warning,
}

#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Quiet,
    Selected,
    Primary,
    Disabled,
}

impl Palette {
    pub fn text(&self, label: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(14.))
            .text_color(rgb(self.ink))
            .child(label.into())
    }

    pub fn caption(&self, label: impl Into<SharedString>) -> Div {
        self.text(label)
            .text_size(px(13.))
            .text_color(rgb(self.muted))
    }

    pub fn status(&self, label: impl Into<SharedString>, tone: Tone) -> Div {
        let (ink, surface) = match tone {
            Tone::Neutral => (self.muted, self.raised),
            Tone::Accent => (self.lilac, self.selected),
            Tone::Good => (self.ok, self.good_surface),
            Tone::Warning => (self.warn, self.warn_surface),
        };
        row()
            .flex_none()
            .gap(px(6.))
            .px(px(10.))
            .h(px(24.))
            .rounded_full()
            .bg(rgb(surface))
            .text_color(rgb(ink))
            .text_size(px(13.))
            .child(div().size(px(6.)).rounded_full().bg(rgb(ink)))
            .child(label.into())
    }

    /// Shapes, contrast and keyboard behavior are shared by all surfaces.
    pub fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        style: ButtonStyle,
    ) -> Stateful<Div> {
        let label = label.into();
        let (bg, ink, hover) = match style {
            ButtonStyle::Quiet => (self.surface, self.muted, self.raised),
            ButtonStyle::Selected => (self.selected, self.lilac, self.selected_hover),
            ButtonStyle::Primary => (self.primary, self.on_primary, self.action_hover),
            ButtonStyle::Disabled => (self.raised, self.muted, self.raised),
        };
        let control = row()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .h(px(36.))
            .px(px(12.))
            .rounded(px(8.))
            .justify_center()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_size(px(14.))
            .border_1()
            .border_color(rgb(if matches!(style, ButtonStyle::Quiet) {
                self.line
            } else {
                bg
            }))
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .child(div().min_w_0().truncate().child(label));
        if matches!(style, ButtonStyle::Disabled) {
            return control;
        }
        let hover_ink = if matches!(style, ButtonStyle::Primary) {
            self.on_primary
        } else {
            self.ink
        };
        control
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(hover)).text_color(rgb(hover_ink)))
            .focus_visible(|s| s.border_color(rgb(self.lilac)))
            .active(|s| {
                s.bg(rgb(self.primary_deep))
                    .text_color(rgb(self.on_primary))
            })
    }
}
