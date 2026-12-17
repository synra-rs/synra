//! Shared visual language. Plugin authors never receive these GPUI handles.
mod input;
pub mod palette;

use gpui::{Div, ElementId, Role, SharedString, Stateful, div, prelude::*, px, rgb};
pub use input::{QueryChanged, TextField};
use palette::*;

pub fn row() -> Div {
    div().flex().items_center()
}

pub fn column() -> Div {
    div().flex().flex_col()
}

pub fn text(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.))
        .text_color(rgb(INK))
        .child(label.into())
}

pub fn caption(label: impl Into<SharedString>) -> Div {
    text(label).text_size(px(12.)).text_color(rgb(MUTED))
}

#[derive(Clone, Copy)]
pub enum Tone {
    Neutral,
    Accent,
    Good,
    Warning,
}

pub fn status(label: impl Into<SharedString>, tone: Tone) -> Div {
    let (ink, surface) = match tone {
        Tone::Neutral => (MUTED, RAISED),
        Tone::Accent => (LILAC, SELECTED),
        Tone::Good => (OK, 0x16302d),
        Tone::Warning => (WARN, 0x352821),
    };
    row()
        .flex_none()
        .gap(px(6.))
        .px(px(10.))
        .h(px(24.))
        .rounded_full()
        .bg(rgb(surface))
        .text_color(rgb(ink))
        .text_size(px(12.))
        .child(div().size(px(6.)).rounded_full().bg(rgb(ink)))
        .child(label.into())
}

#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Quiet,
    Selected,
    Primary,
    Disabled,
}

/// Shapes, contrast and keyboard behavior are shared by all surfaces.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: ButtonStyle,
) -> Stateful<Div> {
    let label = label.into();
    let (bg, ink, hover) = match style {
        ButtonStyle::Quiet => (SURFACE, MUTED, RAISED),
        ButtonStyle::Selected => (SELECTED, LILAC, 0x392b5c),
        ButtonStyle::Primary => (PRIMARY_DEEP, 0xffffff, 0x7150e1),
        ButtonStyle::Disabled => (RAISED, MUTED, RAISED),
    };
    let control = row()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .h(px(34.))
        .px(px(13.))
        .rounded(px(8.))
        .justify_center()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(bg))
        .bg(rgb(bg))
        .text_color(rgb(ink))
        .child(div().min_w_0().truncate().child(label));
    if matches!(style, ButtonStyle::Disabled) {
        return control;
    }
    control
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover)).text_color(rgb(0xffffff)))
        .focus_visible(|s| s.border_color(rgb(LILAC)))
        .active(|s| s.bg(rgb(PRIMARY_DEEP)).text_color(rgb(0xffffff)))
}
