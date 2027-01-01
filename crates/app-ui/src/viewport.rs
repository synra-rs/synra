//! Reveal only a newly focused control. Repainting an unchanged page must
//! leave the user's wheel position alone, even while an editor has focus.
use gpui::{
    App, Bounds, Div, ElementId, FocusHandle, Pixels, ScrollHandle, WeakFocusHandle, Window,
    canvas, prelude::*, px,
};

pub(crate) fn focus_changed(window: &mut Window, cx: &App) -> bool {
    let focused = window.focused(cx).map(|handle| handle.downgrade());
    window.with_global_id("plugin-navigation".into(), |id, w| {
        w.with_element_state(id, |old: Option<Option<WeakFocusHandle>>, _| {
            (focused.is_some() && old.flatten() != focused, focused)
        })
    })
}

/// A different package, review or page must start at the top. GPUI drops
/// the scroll state as soon as this identity leaves the rendered tree.
pub(crate) fn scroll_for(window: &mut Window, id: impl Into<ElementId>) -> ScrollHandle {
    window.with_global_id(id.into(), |id, w| {
        w.with_element_state(id, |old: Option<ScrollHandle>, _| {
            let scroll = old.unwrap_or_default();
            (scroll.clone(), scroll)
        })
    })
}

pub(crate) fn read_page(scroll: &ScrollHandle, key: &str, window: &mut Window) {
    let mut offset = scroll.offset();
    let step = (scroll.bounds().size.height - px(32.)).max(px(1.));
    let end = -scroll.max_offset().y;
    offset.y = match key {
        "home" => px(0.),
        "end" => end,
        "pageup" => (offset.y + step).min(px(0.)),
        "pagedown" => (offset.y - step).max(end),
        _ => return,
    };
    if offset != scroll.offset() {
        scroll.set_offset(offset);
        window.refresh();
    }
}

/// A short form or row can contain several controls. Keep their labels and
/// context visible together, without adding a keyboard stop to the row.
#[derive(IntoElement)]
pub(crate) struct FocusRow {
    id: ElementId,
    scroll: ScrollHandle,
    content: Div,
}

pub(crate) fn focus_row(scroll: &ScrollHandle, id: impl Into<ElementId>, content: Div) -> FocusRow {
    FocusRow {
        id: id.into(),
        scroll: scroll.clone(),
        content,
    }
}

impl RenderOnce for FocusRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        type State = (FocusHandle, Option<WeakFocusHandle>);
        let (handle, changed) = window.with_global_id(self.id.clone(), |id, w| {
            w.with_element_state(id, |old: Option<State>, w| {
                let (handle, previous) =
                    old.unwrap_or_else(|| (cx.focus_handle().tab_stop(false), None));
                let focused = w.focused(cx).map(|h| h.downgrade());
                let changed = focused.is_some() && previous != focused;
                ((handle.clone(), changed), (handle, focused))
            })
        });
        let reveal = changed && handle.contains_focused(window, cx);
        self.content
            .debug_selector(|| self.id.to_string())
            .id(self.id)
            .track_focus(&handle)
            .when(reveal, |row| row.child(button_marker(self.scroll)))
    }
}

/// Sample the button's actual bounds, including any column and grid offsets.
/// An absolute child doesn't participate in flex layout or receive clicks.
pub(crate) fn button_marker(scroll: ScrollHandle) -> impl gpui::IntoElement {
    canvas(
        move |bounds, w, cx| reveal(&scroll, bounds, w, cx),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub(crate) fn reveal(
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
