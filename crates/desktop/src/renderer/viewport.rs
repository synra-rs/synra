//! Reveal only a newly focused control. Repainting an unchanged page must
//! leave the user's wheel position alone, even while an editor has focus.
use gpui::{App, Bounds, Pixels, ScrollHandle, Styled, WeakFocusHandle, Window, canvas, px};

pub(super) fn focus_changed(window: &mut Window, cx: &App) -> bool {
    let focused = window.focused(cx).map(|handle| handle.downgrade());
    window.with_global_id("plugin-navigation".into(), |id, w| {
        w.with_element_state(id, |old: Option<Option<WeakFocusHandle>>, _| {
            (focused.is_some() && old.flatten() != focused, focused)
        })
    })
}

/// Sample the button's actual bounds, including any column and grid offsets.
/// An absolute child doesn't participate in flex layout or receive clicks.
pub(super) fn button_marker(scroll: ScrollHandle) -> impl gpui::IntoElement {
    canvas(
        move |bounds, w, cx| reveal(&scroll, bounds, w, cx),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub(super) fn reveal(
    scroll: &ScrollHandle,
    target: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let viewport = scroll.bounds();
    let margin = px(6.);
    let distance = if target.top() < viewport.top() {
        viewport.top() + margin - target.top()
    } else if target.bottom() > viewport.bottom() {
        viewport.bottom() - margin - target.bottom()
    } else {
        return;
    };
    let old = scroll.offset();
    let y = (old.y + distance).clamp(-scroll.max_offset().y, px(0.));
    if y == old.y {
        return;
    }
    let scroll = scroll.clone();
    let focus = window.focused(cx).map(|handle| handle.downgrade());
    // Defer until GPUI releases its prepaint borrows. A newer focus or a user
    // scroll in the meantime takes precedence over this measurement.
    window.defer(cx, move |w, cx| {
        if scroll.offset() == old && focus == w.focused(cx).map(|handle| handle.downgrade()) {
            scroll.set_offset(gpui::point(old.x, y));
            w.refresh();
        }
    });
}
