mod buffer;
mod keyboard;
mod native;
mod paint;

use std::collections::VecDeque;

use crate::{palette::*, row};
use buffer::Buffer;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, MouseButton, Pixels, Role, SharedString,
    Window, prelude::*, px, rgb,
};

pub struct QueryChanged(pub String);

pub struct Search {
    label: SharedString,
    focus: FocusHandle,
    buffer: Buffer,
    layout: Option<paint::Layout>,
    undo: VecDeque<Buffer>,
    redo: Vec<Buffer>,
    dragging: bool,
}

impl EventEmitter<QueryChanged> for Search {}

impl Focusable for Search {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Search {
    pub fn new(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            focus: cx.focus_handle().tab_stop(true),
            buffer: Buffer::default(),
            layout: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            dragging: false,
        }
    }

    pub fn composing(&self) -> bool {
        self.buffer.marked.is_some()
    }

    fn remember(&mut self) {
        if !self.composing() {
            if self.undo.len() >= 50 {
                self.undo.pop_front();
            }
            self.undo.push_back(self.buffer.clone());
            self.redo.clear();
        }
    }

    fn changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        if !self.composing() {
            cx.emit(QueryChanged(self.buffer.text.clone()));
        }
        cx.notify();
    }

    fn selection_changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn hit(&self, x: Pixels) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        if self.buffer.text.is_empty() {
            return Some(0);
        }
        if layout.line.text.as_ref() != self.buffer.text {
            return None;
        }
        Some(layout.line.closest_index_for_x(x - layout.left))
    }
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        row()
            .id("query")
            .w_full()
            .h(px(40.))
            .px(px(12.))
            .gap(px(10.))
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .aria_value(self.buffer.text.clone())
            .track_focus(&self.focus)
            .cursor(gpui::CursorStyle::IBeam)
            .text_size(px(14.))
            .text_color(rgb(INK))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(10.))
            .bg(rgb(SCREEN))
            .focus(|s| s.border_color(rgb(PRIMARY)))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, w, cx| {
                    this.focus.focus(w, cx);
                    if this.composing() {
                        return;
                    }
                    if let Some(i) = this.hit(ev.position.x) {
                        this.buffer.select(i, ev.modifiers.shift);
                        this.dragging = true;
                        this.selection_changed(w, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, w, cx| {
                if this.dragging
                    && ev.dragging()
                    && let Some(i) = this.hit(ev.position.x)
                {
                    this.buffer.select(i, true);
                    this.selection_changed(w, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .child(paint::lens())
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(paint::line(cx.entity())),
            )
    }
}
