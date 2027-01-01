//! Logical dimensions shared across the desktop and plugin surfaces.
pub const BODY: f32 = 14.;
pub const CAPTION: f32 = 13.;
pub const CONTROL_HEIGHT: f32 = 36.;
pub const CONTROL_RADIUS: f32 = 8.;
pub const CONTROL_PADDING: f32 = 12.;
pub const ROW_RADIUS: f32 = 10.;
pub const PANEL_RADIUS: f32 = 14.;
pub const DIALOG_PADDING: f32 = 24.;
pub const ACTION_GAP: f32 = 8.;

/// Hosted touch surfaces may start in touch mode before the first input.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum InputMode {
    Pointer,
    Touch,
}
impl gpui::Global for InputMode {}

pub fn touch(window: &gpui::Window, cx: &gpui::App) -> bool {
    window.last_input_was_touch() || cx.try_global::<InputMode>() == Some(&InputMode::Touch)
}

pub const TOUCH_HEIGHT: f32 = 44.;
