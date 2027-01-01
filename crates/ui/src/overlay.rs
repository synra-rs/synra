//! Window-local modal mechanics. The caller supplies the permitted actions
//! and owns confirmation, cancellation, request validity and return focus.
use gpui::{App, Div, FocusHandle, Window, div, prelude::*, rgba};

pub fn modal_layer(modal: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x09071499))
        .occlude()
        .child(modal)
}

/// Keep Tab inside a modal. A neutral starting point enters at the first
/// enabled action (or the last one when moving backwards).
pub fn cycle_focus(order: &[&FocusHandle], backwards: bool, window: &mut Window, cx: &mut App) {
    if order.is_empty() {
        return;
    }
    let current = order.iter().position(|handle| handle.is_focused(window));
    let index = if backwards {
        (current.unwrap_or(0) + order.len() - 1) % order.len()
    } else {
        current.map_or(0, |i| (i + 1) % order.len())
    };
    order[index].focus(window, cx);
}
