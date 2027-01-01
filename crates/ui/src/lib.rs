//! Shared visual language. Plugin authors never receive these GPUI handles.
mod button;
mod favorite;
mod layout;
mod menu;
pub use layout::{Disclosure, action_bar, split_view};
pub use menu::{ActionMenu, MenuEntry, dismiss_menu};
mod input;
pub mod metrics;
pub mod overlay;
pub mod palette;
mod relation;

pub use button::Button;
use gpui::{Div, SharedString, div, prelude::*, px, rgb};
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
            .text_size(px(metrics::BODY))
            .text_color(rgb(self.ink))
            .child(label.into())
    }

    /// Static information with its own AccessKit node. Plain child strings are
    /// decorative, e.g. when their enclosing button already supplies the label.
    pub fn readable(&self, id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Div {
        let label: SharedString = label.into();
        let id: gpui::ElementId = id.into();
        div()
            .text_size(px(metrics::BODY))
            .text_color(rgb(self.ink))
            .child(gpui::Text::new(id, label))
    }

    pub fn note(&self, id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Div {
        self.readable(id, label)
            .text_size(px(metrics::CAPTION))
            .text_color(rgb(self.muted))
    }

    pub fn caption(&self, label: impl Into<SharedString>) -> Div {
        self.text(label)
            .text_size(px(metrics::CAPTION))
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
            .text_size(px(metrics::CAPTION))
            .child(div().size(px(6.)).rounded_full().bg(rgb(ink)))
            .child(label.into())
    }
}
