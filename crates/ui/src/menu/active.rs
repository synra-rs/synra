//! Hover does not move focus. Allow the owning window to dismiss a menu
//! even when Escape was delivered to a different panel.
use super::State;
use gpui::{App, Entity, Global, WeakEntity, Window, WindowId};
use std::collections::HashMap;

#[derive(Default)]
struct Active(HashMap<WindowId, WeakEntity<State>>);
impl Global for Active {}

pub(super) fn track(menu: &Entity<State>, window: &Window, cx: &mut App) {
    let slots = &mut cx.default_global::<Active>().0;
    slots.retain(|_, old| old.upgrade().is_some());
    slots.insert(window.window_handle().window_id(), menu.downgrade());
}

pub fn dismiss_menu(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let Some(menu) = cx
        .default_global::<Active>()
        .0
        .remove(&id)
        .and_then(|m| m.upgrade())
    else {
        return false;
    };
    menu.update(cx, |state, cx| {
        if state.mode == super::Mode::Closed {
            return false;
        }
        state.close(window, cx);
        true
    })
}
