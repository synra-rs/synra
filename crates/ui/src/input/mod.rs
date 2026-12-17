mod buffer;
mod native;
mod paint;

use std::collections::VecDeque;

use crate::{palette::*, row};
use buffer::Buffer;
use gpui::{
    App, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, Pixels, Role, SharedString, Window, prelude::*, px, rgb,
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

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing() {
            return;
        }
        let key = &event.keystroke;
        let shift = key.modifiers.shift;
        let name = key.key.as_str();
        if key.modifiers.secondary(cx) {
            match name {
                "a" => {
                    self.buffer.anchor = 0;
                    self.buffer.caret = self.buffer.text.len();
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard() {
                        self.paste(item, window, cx);
                    }
                }
                "c" | "x" => {
                    let selection = self.buffer.selection();
                    if !selection.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.buffer.text[selection].to_owned(),
                        ));
                        if name == "x" {
                            self.replace_text_in_range(None, "", window, cx);
                        }
                    }
                }
                "z" | "y" => {
                    if shift || name == "y" {
                        if let Some(next) = self.redo.pop() {
                            self.undo
                                .push_back(std::mem::replace(&mut self.buffer, next));
                        }
                    } else if let Some(prev) = self.undo.pop_back() {
                        self.redo.push(std::mem::replace(&mut self.buffer, prev));
                    }
                    self.changed(window, cx);
                }
                _ => return,
            }
        } else {
            match name {
                "left" | "right" => self.buffer.step(name == "right", shift),
                "home" => self.buffer.select(0, shift),
                "end" => self.buffer.select(self.buffer.text.len(), shift),
                "backspace" | "delete" => {
                    self.remember();
                    if self.buffer.selection().is_empty() {
                        self.buffer.step(name == "delete", true);
                    }
                    self.buffer.replace(None, "", false, None);
                    self.changed(window, cx);
                }
                "escape" if !self.buffer.text.is_empty() => {
                    self.remember();
                    self.buffer = Buffer::default();
                    self.changed(window, cx);
                }
                _ => return,
            }
        }
        self.selection_changed(window, cx);
        cx.stop_propagation();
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
