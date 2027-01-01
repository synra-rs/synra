//! A window-local disclosure. Hover never steals keyboard focus.
use super::{ButtonStyle, column, palette::current, row};
use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, KeyDownEvent, Task, Window, div,
    prelude::*, px, rgb,
};
use std::time::Duration;

pub struct MenuEntry {
    label: &'static str,
    enabled: bool,
    danger: bool,
    separator: bool,
    run: super::button::Activation,
}

impl MenuEntry {
    pub fn new(
        label: &'static str,
        run: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label,
            enabled: true,
            run: Box::new(run),
            danger: false,
            separator: false,
        }
    }

    pub fn destructive(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn separated(mut self) -> Self {
        self.separator = true;
        self
    }
}

#[derive(IntoElement)]
pub struct ActionMenu {
    id: String,
    label: &'static str,
    entries: Vec<MenuEntry>,
}

impl ActionMenu {
    pub fn new(id: String, label: &'static str, entries: Vec<MenuEntry>) -> Self {
        Self { id, label, entries }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Closed,
    Hover,
    Pinned,
}

struct State {
    mode: Mode,
    trigger_bounds: gpui::Bounds<gpui::Pixels>,
    over_trigger: bool,
    over_panel: bool,
    trigger: FocusHandle,
    items: Vec<FocusHandle>,
    timer: Option<Task<()>>,
}

impl State {
    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.timer = None;
        self.mode = Mode::Closed;
        self.over_panel = false;
        if self.items.iter().any(|item| item.is_focused(w)) {
            self.trigger.focus(w, cx);
        }
        cx.notify();
    }

    fn hover(&mut self, trigger: bool, inside: bool, cx: &mut Context<Self>) {
        if trigger {
            self.over_trigger = inside;
        } else {
            self.over_panel = inside;
        }
        self.timer = None;
        let next = match (self.mode, self.over_trigger || self.over_panel) {
            (Mode::Closed, true) => Mode::Hover,
            (Mode::Hover, false) => Mode::Closed,
            _ => return,
        };
        self.timer = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            let _ = weak.update(cx, |menu, cx| {
                menu.mode = next;
                cx.notify();
            });
        }));
    }

    fn pin(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.timer = None;
        self.mode = Mode::Pinned;
        if let Some(first) = self.items.first() {
            first.focus(w, cx);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.mode != Mode::Pinned {
            if matches!(key, "down" | "up") {
                self.pin(w, cx);
                if key == "up"
                    && let Some(last) = self.items.last()
                {
                    last.focus(w, cx);
                }
            } else if key == "escape" && self.mode == Mode::Hover {
                self.close(w, cx);
            } else {
                return;
            }
        } else {
            let len = self.items.len();
            if len == 0 {
                return;
            }
            let index = self
                .items
                .iter()
                .position(|item| item.is_focused(w))
                .unwrap_or_default();
            match key {
                "up" => self.items[(index + len - 1) % len].focus(w, cx),
                "down" => self.items[(index + 1) % len].focus(w, cx),
                "home" => self.items[0].focus(w, cx),
                "end" => self.items[len - 1].focus(w, cx),
                "escape" => self.close(w, cx),
                "tab" => {
                    self.close(w, cx);
                    return;
                }
                _ => return,
            }
        }
        w.prevent_default();
        cx.stop_propagation();
    }
}

impl RenderOnce for ActionMenu {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.entries.len();
        let menu = w.use_keyed_state(format!("{}-{count}", self.id), cx, |_, cx| State {
            mode: Mode::Closed,
            trigger_bounds: Default::default(),
            over_trigger: false,
            over_panel: false,
            timer: None,
            trigger: cx.focus_handle().tab_stop(true),
            items: (0..count).map(|_| cx.focus_handle()).collect(),
        });
        let ui = current(cx);
        let open = menu.read(cx).mode != Mode::Closed;
        let trigger = ui
            .button(
                "more",
                "•••",
                if open {
                    ButtonStyle::Selected
                } else {
                    ButtonStyle::Quiet
                },
            )
            .w(px(42.))
            .px_0()
            .aria_label(self.label)
            .aria_expanded(open)
            .track_focus(&menu.read(cx).trigger)
            .debug_selector(|| "more-actions".into())
            .on_click({
                let state = menu.clone();
                move |_, w, cx| {
                    state.update(cx, |s, cx| {
                        if s.mode == Mode::Pinned {
                            s.close(w, cx)
                        } else {
                            s.pin(w, cx)
                        }
                    })
                }
            });
        let mut root = div()
            .relative()
            .on_children_prepainted({
                let menu = menu.clone();
                move |bounds, _, cx| {
                    if let Some(trigger) = bounds.first()
                        && *trigger != menu.read(cx).trigger_bounds
                    {
                        menu.update(cx, |state, cx| {
                            state.trigger_bounds = *trigger;
                            if open {
                                cx.notify();
                            }
                        });
                    }
                }
            })
            .id(self.id)
            .flex_none()
            .child(trigger)
            .on_hover({
                let state = menu.clone();
                move |inside, _, cx| state.update(cx, |s, cx| s.hover(true, *inside, cx))
            })
            .on_key_down({
                let state = menu.clone();
                move |ev, w, cx| state.update(cx, |s, cx| s.key(ev, w, cx))
            });
        if open {
            let content = panel(self.entries, &menu, cx);
            let popup = gpui::anchored()
                .anchor(gpui::Anchor::TopRight)
                .attach(menu.read(cx).trigger_bounds, gpui::Anchor::BottomRight)
                .snap_to_window_with_margin(px(6.))
                .child(content);
            root = root.child(gpui::deferred(popup).with_priority(1));
        }
        root
    }
}

fn panel(entries: Vec<MenuEntry>, menu: &Entity<State>, cx: &App) -> Div {
    let ui = current(cx);
    let mut content = column()
        .id("options")
        .debug_selector(|| "action-panel".into())
        .w(px(196.))
        .max_h(px(306.))
        .p_1()
        .rounded(px(12.))
        .bg(rgb(ui.raised))
        .shadow_lg()
        .border_1()
        .border_color(rgb(ui.line))
        .occlude()
        .on_hover({
            let menu = menu.clone();
            move |inside, _, cx| menu.update(cx, |s, cx| s.hover(false, *inside, cx))
        })
        .on_mouse_down_out({
            let menu = menu.clone();
            move |event, w, cx| {
                menu.update(cx, |s, cx| {
                    if !s.trigger_bounds.contains(&event.position) {
                        s.close(w, cx)
                    }
                })
            }
        });
    for (index, entry) in entries.into_iter().enumerate() {
        if entry.separator && index > 0 {
            content = content.child(div().my(px(4.)).h(px(1.)).bg(rgb(ui.line)));
        }
        let label = ui
            .text(entry.label)
            .when(entry.enabled && entry.danger, |text| {
                text.text_color(rgb(ui.danger))
            });
        let state = menu.clone();
        let item = ui
            .row_button(
                ("entry", index),
                entry.label,
                row().px_3().h(px(36.)).child(label),
                entry.enabled,
            )
            .track_focus(&state.read(cx).items[index])
            .tab_stop(false)
            .on_click(move |event, w, cx| {
                state.update(cx, |s, cx| s.close(w, cx));
                (entry.run)(event, w, cx);
            });
        content = content.child(item);
    }
    div().pt(px(6.)).child(content)
}
