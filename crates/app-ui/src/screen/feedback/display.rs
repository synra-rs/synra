use super::*;
use gpui::{App, Role, Task};
use std::time::Duration;

#[derive(Default)]
struct Display {
    page: Option<Page>,
    last: Option<String>,
    expired: bool,
    timeout: Option<Task<()>>,
}

impl Display {
    fn observe(&mut self, value: Option<String>, cx: &mut Context<Self>) {
        if self.last == value {
            return;
        }
        self.last = value;
        self.expired = false;
        self.timeout = self.last.as_ref().map(|_| {
            cx.spawn(async |weak, cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = weak.update(cx, |state, cx| {
                    state.expired = true;
                    cx.notify();
                });
            })
        });
    }
}

#[derive(IntoElement)]
pub(in crate::screen) struct Feedback {
    pub(super) request_visible: bool,
    pub(super) guest: bool,
    pub(super) opened: std::rc::Rc<std::cell::Cell<bool>>,
    pub(super) page: Page,
    pub(super) failure: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) fallback: String,
    pub(super) tasks: Vec<Div>,
    pub(super) active: usize,
    pub(super) caption: &'static str,
    pub(super) close: &'static str,
}

impl RenderOnce for Feedback {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui = current(cx);
        let top = f32::from(w.viewport_size().height) < 330. && !self.guest;
        let display = w.use_keyed_state("feedback", cx, |_, _| Display::default());
        display.update(cx, |s, cx| {
            if s.page != Some(self.page) {
                s.page = Some(self.page);
                self.opened.set(false);
            }
            s.observe(self.notice, cx);
            if s.last.is_none() && self.failure.is_none() && self.tasks.is_empty() {
                self.opened.set(false);
            }
        });
        let state = display.read(cx);
        let visible = (!state.expired).then_some(state.last.as_ref()).flatten();
        let message = self.failure.as_ref().or(visible).unwrap_or(&self.fallback);
        let color = if self.failure.is_some() {
            ui.danger
        } else if visible.is_some() {
            ui.lilac
        } else {
            ui.muted
        };
        let available = self.failure.is_some() || state.last.is_some() || !self.tasks.is_empty();
        let open = available && self.opened.get();
        let line = ui
            .caption(message.clone())
            .text_color(rgb(color))
            .flex_1()
            .min_w_0()
            .truncate();
        let toast = visible.filter(|_| self.failure.is_none() && !open && !self.request_visible);
        let mut area = row().relative().flex_1().min_w_0().gap(px(8.)).child(
            div()
                .id("status-line")
                .role(Role::Status)
                .aria_label(message.clone())
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .when(toast.is_none(), |el| el.child(line)),
        );
        if let Some(message) = toast {
            area = area.child(
                div()
                    .absolute()
                    .when_else(top, |el| el.top(px(48.)), |el| el.bottom(px(48.)))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        ui.text(message.clone())
                            .truncate()
                            .px_3()
                            .py_2()
                            .bg(rgb(ui.ink))
                            .text_color(rgb(ui.surface))
                            .rounded(px(10.))
                            .shadow_lg(),
                    ),
            );
        }
        if !available {
            return area.into_any_element();
        }
        let label = if open {
            self.close.into()
        } else if self.active > 0 {
            format!("{} · {}", self.caption, self.active)
        } else {
            self.caption.to_owned()
        };
        let toggle = ui
            .button(
                "feedback-toggle",
                label,
                if self.active > 0 {
                    ButtonStyle::Selected
                } else {
                    ButtonStyle::Quiet
                },
            )
            .debug_selector(|| "feedback-button".into())
            .aria_expanded(open)
            .flex_none()
            .on_click({
                let opened = self.opened.clone();
                move |_, _, cx| {
                    opened.set(!open);
                    cx.refresh_windows();
                }
            });
        area = area.child(toggle);
        if open {
            let error = self.failure;
            let details = ui
                .panel()
                .p_4()
                .gap_3()
                .shadow_lg()
                .child(ui.section_heading(self.caption))
                .child(
                    column()
                        .id("feedback-items")
                        .overflow_y_scroll()
                        .max_h(px(
                            (f32::from(w.viewport_size().height) - 204.).clamp(46., 244.)
                        ))
                        .gap_3()
                        .when_some(error, |el, text| {
                            el.child(ui.text(text).text_color(rgb(ui.danger)))
                        })
                        .when_some(state.last.clone(), |el, text| el.child(ui.text(text)))
                        .children(self.tasks),
                );
            let popup = div()
                .absolute()
                .when_else(top, |el| el.top(px(44.)), |el| el.bottom(px(44.)))
                .right_0()
                .w_full()
                .max_w(px(440.))
                .id("feedback-popover")
                .debug_selector(|| "activity".into())
                .occlude()
                .on_mouse_down_out({
                    let opened = self.opened.clone();
                    move |_, _, cx| {
                        opened.set(false);
                        cx.refresh_windows();
                    }
                })
                .child(details);
            area = area.child(popup);
        }
        div()
            .id("window-feedback")
            .flex_1()
            .min_w_0()
            .child(area)
            .into_any_element()
    }
}
