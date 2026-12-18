//! Focus follows a stable action. A press/release pair belongs to just one
//! publication, even when focus and the visible label survive a new read.
use super::Renderer;
use gpui::{App, Div, FocusHandle, SharedString, Stateful, Window, prelude::*};
use synra_host::{Activation, view::Component};
use synra_ui::ButtonStyle;

#[cfg(all(test, feature = "smoke"))]
mod tests;

#[derive(Default)]
struct ActionState {
    button: Option<(Box<str>, FocusHandle)>,
    last: Option<Activation>,
    generation: u32,
}

impl ActionState {
    fn follow(&mut self, control: &Component, ready: bool, cx: &App) {
        let Component::Button {
            enabled: true,
            binding,
            ..
        } = control
        else {
            self.button = None;
            return;
        };
        match &mut self.button {
            Some((old, focus)) if old == binding => {
                if self.last.is_some() != ready {
                    *focus = focus.clone().tab_stop(ready);
                }
            }
            _ => self.button = Some((binding.clone(), cx.focus_handle().tab_stop(ready))),
        }
    }
}

impl<F: Fn(Activation, &mut Window, &mut App) + 'static + Clone> Renderer<'_, F> {
    pub(super) fn button(
        &self,
        node: u32,
        control: &Component,
        label: SharedString,
        event: Option<Activation>,
        window: &mut Window,
        cx: &App,
    ) -> Stateful<Div> {
        // Allocate state at the owning view, before GPUI enters any layout
        // columns. Moving a button to a different row keeps its focus handle.
        let (generation, focus) = window.with_global_id(("plugin-action", node).into(), |id, w| {
            w.with_element_state(id, |old: Option<ActionState>, _| {
                let mut state = old.unwrap_or_default();
                if let Some(previous) = &state.last
                    && !self.session.accepts(previous)
                {
                    state.generation = state.generation.wrapping_add(1);
                }
                state.follow(control, event.is_some(), cx);
                state.last = event.clone();
                let focus = state.button.as_ref().map(|(_, handle)| handle.clone());
                ((state.generation, focus), state)
            })
        });

        // GPUI keys mouse and keyboard down state by element ID. A new
        // publication must never receive the matching up event of the old one.
        let id = (
            "plugin-press",
            (u64::from(generation) << 32) | u64::from(node),
        );
        let style = if event.is_some() {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Disabled
        };
        let mut button = self.ui.button(id, label, style);
        if let Some(focus) = focus
            && (event.is_some() || focus.is_focused(window))
        {
            // While the host is reading, keep the focused node in the focus
            // path but give it no listener and no new tab stop.
            button = button.track_focus(&focus);
        }
        if let Some(event) = event {
            let dispatch = self.dispatch.clone();
            button = button.on_click(move |_, window, cx| dispatch(event.clone(), window, cx));
        }
        button
    }
}
