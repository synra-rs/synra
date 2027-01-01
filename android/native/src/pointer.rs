//! Android delivers mouse buttons separately from single-finger gestures.
//! Only the GPUI app thread may dispatch window events.
#![allow(unsafe_code)]
use gpui::{
    App, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, ScrollEvent, point, px,
};
use jni::{EnvUnowned, objects::JObject};
use std::sync::OnceLock;
use synra_ui::metrics::InputMode;

struct Pointer {
    action: i32,
    button: i32,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    meta: i32,
}

static INPUT: OnceLock<async_channel::Sender<Pointer>> = OnceLock::new();

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_pointer(
    _env: EnvUnowned,
    _activity: JObject,
    action: i32,
    button: i32,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    meta: i32,
) {
    if let Some(sender) = INPUT.get() {
        let _ = sender.try_send(Pointer {
            action,
            button,
            x,
            y,
            dx,
            dy,
            meta,
        });
    }
}

impl Pointer {
    fn event(&self) -> PlatformInput {
        let position = point(px(self.x), px(self.y));
        let modifiers = Modifiers {
            shift: self.meta & 1 != 0,
            alt: self.meta & 2 != 0,
            control: self.meta & 4096 != 0,
            platform: self.meta & 65536 != 0,
            ..Default::default()
        };
        let button = match self.button {
            2 => MouseButton::Right,
            4 => MouseButton::Middle,
            _ => MouseButton::Left,
        };
        match self.action {
            0 => PlatformInput::MouseDown(MouseDownEvent {
                position,
                modifiers,
                button,
                click_count: 1,
                first_mouse: false,
            }),
            1 => PlatformInput::MouseUp(MouseUpEvent {
                position,
                modifiers,
                button,
                click_count: 1,
            }),
            8 => PlatformInput::Scroll(ScrollEvent {
                position,
                modifiers,
                delta: ScrollDelta::Lines(point(self.dx, self.dy)),
                ..Default::default()
            }),
            10 => PlatformInput::MouseExited(MouseExitEvent {
                position,
                modifiers,
                pressed_button: None,
            }),
            _ => PlatformInput::MouseMove(MouseMoveEvent {
                position,
                modifiers,
                pressed_button: (self.button != 0).then_some(button),
            }),
        }
    }
}

pub(crate) fn listen(cx: &mut App) {
    let (tx, rx) = async_channel::unbounded();
    if INPUT.set(tx).is_err() {
        return;
    }
    cx.set_global(InputMode::Touch);
    cx.spawn(async move |cx| {
        while let Ok(input) = rx.recv().await {
            cx.update(|cx| {
                let mode = if input.action == -1 {
                    InputMode::Touch
                } else {
                    InputMode::Pointer
                };
                if *cx.global::<InputMode>() != mode {
                    cx.set_global(mode);
                    cx.refresh_windows();
                }
                if mode == InputMode::Pointer
                    && let Some(window) = cx.windows().first()
                {
                    let _ = window.update(cx, |_, window, cx| {
                        window.dispatch_event(input.event(), cx);
                    });
                }
            });
        }
    })
    .detach();
}
