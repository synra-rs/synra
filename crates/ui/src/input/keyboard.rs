use gpui::{ClipboardItem, Context, EntityInputHandler, KeyDownEvent, Window};

use super::{Buffer, TextField};

impl TextField {
    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                "escape" if self.clear_on_escape && !self.buffer.text.is_empty() => {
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
}
