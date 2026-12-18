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

/// Application-supplied messages keep language selection out of the input buffer.
pub struct InputMessages {
    pub invalid_line: fn(usize, &App) -> String,
}

impl gpui::Global for InputMessages {}

pub struct QueryChanged(pub String);

pub struct TextField {
    label: SharedString,
    focus: FocusHandle,
    buffer: Buffer,
    layout: Option<paint::Layout>,
    undo: VecDeque<Buffer>,
    redo: Vec<Buffer>,
    dragging: bool,
    clear_on_escape: bool,
    limit: Option<usize>,
    error: Option<usize>,
}

impl EventEmitter<QueryChanged> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextField {
    /// Relabel a field without resetting composition, selection or history.
    pub fn set_label(&mut self, label: &'static str, cx: &mut Context<Self>) {
        self.label = label.into();
        cx.notify();
    }

    pub fn search(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(label, None, cx)
    }

    pub fn entry(label: impl Into<SharedString>, limit: usize, cx: &mut Context<Self>) -> Self {
        Self::new(label, Some(limit.min(4096)), cx)
    }

    /// Begin a clean edit with the existing value selected and no undo history.
    pub fn edit(
        label: impl Into<SharedString>,
        limit: usize,
        value: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut field = Self::entry(label, limit, cx);
        field.reset_entry(value, cx);
        field
    }

    /// Reset a search field and its undo history when navigation reveals a new target.
    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        if self.limit.is_none() {
            self.buffer = Buffer::default();
            self.reset_history();
            cx.emit(QueryChanged(String::new()));
            cx.notify();
        }
    }

    /// Replace a pristine entry in place, keeping keyboard focus. Undo must
    /// never restore the value from a previous edit session.
    pub fn reset_entry(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(limit) = self.limit else { return };
        let mut buffer = Buffer::default();
        if !buffer.fits(None, value, limit) {
            self.error = Some(limit);
            cx.notify();
            return;
        }
        buffer.replace(None, value, false, None);
        buffer.anchor = 0;
        self.buffer = buffer;
        self.reset_history();
        cx.notify();
    }

    fn reset_history(&mut self) {
        self.error = None;
        self.layout = None;
        self.dragging = false;
        self.undo.clear();
        self.redo.clear();
    }

    fn new(label: impl Into<SharedString>, limit: Option<usize>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            focus: cx.focus_handle().tab_stop(true),
            buffer: Buffer::default(),
            layout: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            dragging: false,
            clear_on_escape: true,
            limit,
            error: None,
        }
    }

    /// Let the enclosing editor handle Escape without erasing a settings draft.
    pub fn preserve_on_escape(mut self) -> Self {
        self.clear_on_escape = false;
        self
    }

    pub fn composing(&self) -> bool {
        self.buffer.marked.is_some()
    }

    /// Only a committed, nonempty draft may be submitted. The guest never observes edits.
    pub fn draft(&self) -> Option<&str> {
        self.valid_text().filter(|value| !value.trim().is_empty())
    }

    /// Settings may use an explicit empty value to remove an override.
    pub fn valid_text(&self) -> Option<&str> {
        (!self.composing() && self.error.is_none()).then_some(self.buffer.text.as_str())
    }

    fn accept_edit(
        &mut self,
        range: &Option<std::ops::Range<usize>>,
        value: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(limit) = self.limit
            && !self.buffer.fits(range.clone(), value, limit)
        {
            self.error = Some(limit);
            cx.notify();
            return false;
        }
        true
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
        self.error = None;
        self.notify_input(window, cx);
    }

    fn notify_input(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        if self.limit.is_none() && !self.composing() {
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

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = current(cx);
        let field = row()
            .id("text-field")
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
            .text_color(rgb(ui.ink))
            .border_1()
            .border_color(rgb(ui.line))
            .rounded(px(10.))
            .bg(rgb(ui.screen))
            .focus(|s| s.border_color(rgb(ui.primary)))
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
            .when(self.limit.is_none(), |row| row.child(paint::lens(ui)))
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(paint::line(cx.entity())),
            );
        if let Some(limit) = self.error {
            let message = cx.try_global::<InputMessages>().map_or_else(
                || format!("Enter a single line of up to {limit} bytes."),
                |messages| (messages.invalid_line)(limit, cx),
            );
            crate::column()
                .w_full()
                .child(field)
                .child(ui.caption(message))
                .into_any_element()
        } else {
            field.into_any_element()
        }
    }
}
