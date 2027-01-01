//! Focus follows a stable action. A press/release pair belongs to just one
//! publication, even when focus and the visible label survive a new read.
use super::Renderer;
use gpui::{AnyElement, App, Div, FocusHandle, SharedString, Window, prelude::*};
use synra_host::{Activation, view::Component};
use synra_ui::{Button, ButtonStyle};

#[cfg(all(test, feature = "smoke"))]
mod tests;

#[derive(Default)]
struct ActionState {
    button: Option<(Component, FocusHandle)>,
    last: Option<Activation>,
    generation: u32,
}

impl ActionState {
    fn follow(&mut self, control: &Component, ready: bool, cx: &App) {
        if !matches!(
            control,
            Component::Button { enabled: true, .. }
                | Component::EditText { .. }
                | Component::RequestFile { .. }
                | Component::GestureSurface { .. }
                | Component::SelectFile { .. }
        ) {
            self.button = None;
            return;
        }
        match &mut self.button {
            Some((old, focus)) if same_action(old, control) => {
                if self.last.is_some() != ready {
                    *focus = focus.clone().tab_stop(ready);
                }
            }
            _ => self.button = Some((control.clone(), cx.focus_handle().tab_stop(ready))),
        }
    }
}

// A button may relabel itself after a click. For file selection the target
// matters, and an editor's submit action must follow the same draft identity.
fn same_action(old: &Component, new: &Component) -> bool {
    match (old, new) {
        (
            Component::RequestFile {
                binding: a,
                target: x,
                ..
            },
            Component::RequestFile {
                binding: b,
                target: y,
                ..
            },
        ) => a == b && x == y,
        (Component::Button { binding: a, .. }, Component::Button { binding: b, .. }) => a == b,
        _ => old == new,
    }
}

impl<F: Fn(Activation, &mut Window, &mut App) + 'static + Clone> Renderer<'_, F> {
    pub(super) fn gesture(
        &self,
        node: u32,
        control: &Component,
        window: &mut Window,
        cx: &App,
    ) -> AnyElement {
        if cx.try_global::<crate::TouchService>().is_none() {
            return self
                .ui
                .status(
                    self.lang.text(
                        "本设备不支持触摸区域",
                        "Touch input is unavailable on this device",
                    ),
                    synra_ui::Tone::Neutral,
                )
                .into_any_element();
        }
        self.button(
            node,
            control,
            self.lang.text("打开触摸区域", "Open touch area").into(),
            self.session.gesture_activation(node),
            window,
            cx,
        )
        .into_any_element()
    }

    pub(super) fn quiet_control(
        &self,
        node: u32,
        label: SharedString,
        body: Div,
        window: &mut Window,
        cx: &App,
    ) -> Option<AnyElement> {
        let control = self.view.component(node)?;
        if !matches!(
            control,
            Component::Button { .. } | Component::SelectFile { .. } | Component::RequestFile { .. }
        ) {
            return Some(body.into_any_element());
        }
        Some(
            self.pressable(
                node,
                control,
                self.session.activation(node),
                window,
                cx,
                |id, ready| self.ui.row_button(id, label, body, ready),
            )
            .into_any_element(),
        )
    }

    pub(super) fn button(
        &self,
        node: u32,
        control: &Component,
        label: SharedString,
        event: Option<Activation>,
        window: &mut Window,
        cx: &App,
    ) -> Button {
        self.pressable(node, control, event, window, cx, |id, ready| {
            let style = if ready {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Disabled
            };
            self.ui.button(id, label, style)
        })
    }

    pub(super) fn pressable(
        &self,
        node: u32,
        control: &Component,
        event: Option<Activation>,
        window: &mut Window,
        cx: &App,
        build: impl FnOnce((&'static str, u64), bool) -> Button,
    ) -> Button {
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
        let mut button = build(id, event.is_some());
        if let Some(focus) = focus
            && (event.is_some() || focus.is_focused(window))
        {
            // While the host is reading, keep the focused node in the focus
            // path but give it no listener and no new tab stop.
            button = button.track_focus(&focus);
            if let Some(scroll) = self.reveal
                && focus.is_focused(window)
            {
                button = button.marker(super::viewport::button_marker(scroll.clone()));
            }
        }
        if let Some(event) = event {
            let dispatch = self.dispatch.clone();
            button = button.on_click(move |_, window, cx| dispatch(event.clone(), window, cx));
        }
        button
    }
}
