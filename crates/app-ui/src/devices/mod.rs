//! Both launchers mount this entity. The outer application owns the profile.
mod browser;
pub use browser::device_row;
mod dialog;
mod live;
mod pairing;
mod state;
#[cfg(all(test, debug_assertions))]
mod tests;

use crate::{
    art,
    model::{Devices, Filter},
};
use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Role,
    ScrollStrategy, Subscription, Task, UniformListScrollHandle, Window, WindowOptions, div,
    prelude::*, px, rgb,
};
use state::{Command, Review, State};
use std::sync::Arc;
use std::time::Duration;
use synra_host::{DeviceCard, DeviceId, Host, Pairing, PairingAction, Snapshot};
use synra_ui::{ButtonStyle::*, QueryChanged, TextField, Tone, column, palette::*, row};

/// Supplied only by shells with a system back action at the navigation root.
pub struct RootBack(pub fn());
impl gpui::Global for RootBack {}

pub fn open(cx: &mut App, options: WindowOptions, font: Option<&'static str>, host: Arc<Host>) {
    cx.set_global(Appearance::Light);
    let open = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let updates = DevicePage::subscribe(&host, window, cx);
            DevicePage::new(font, host, updates, window, cx)
        })
    });
    cx.spawn(async move |_| {
        if let Err(error) = open.await {
            panic!("device pilot window: {error:#}");
        }
    })
    .detach();
    cx.activate(true);
}

struct DevicePage {
    state: State,
    host: Arc<Host>,
    block: FocusHandle,
    _updates: Task<()>,
    field: Entity<TextField>,
    focus: FocusHandle,
    cancel: FocusHandle,
    apply: FocusHandle,
    scroll: UniformListScrollHandle,
    _query: Subscription,
    notice: Option<(String, Task<()>)>,
    font: Option<&'static str>,
}

impl DevicePage {
    fn new(
        font: Option<&'static str>,
        host: Arc<Host>,
        updates: Task<()>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::search("搜索名称、平台或设备 ID", cx));
        let query = cx.subscribe(&field, |this, _, ev: &QueryChanged, cx| {
            this.state.list.search(&ev.0);
            this.state.detail = false;
            this.show_selection();
            cx.notify();
        });
        let focus = cx.focus_handle().tab_stop(true);
        let snap = host.snapshot();
        let cancel = cx.focus_handle();
        if snap.pairing.is_some() {
            cancel.focus(w, cx);
        } else {
            focus.focus(w, cx);
        }
        Self {
            _updates: updates,
            host,
            state: State::new(snap),
            block: cx.focus_handle(),
            field,
            focus,
            cancel,
            apply: cx.focus_handle(),
            scroll: Default::default(),
            _query: query,
            notice: None,
            font,
        }
    }

    fn show_selection(&self) {
        self.scroll.scroll_to_item(
            self.state.list.position().unwrap_or(0),
            ScrollStrategy::Nearest,
        );
    }

    fn message(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let timeout = cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2400))
                .await;
            let _ = weak.update(cx, |page, cx| {
                page.notice = None;
                cx.notify();
            });
        });
        self.notice = Some((text.into(), timeout));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.state.review.is_some() || self.state.snap.pairing.is_some() {
            return;
        }
        if key == "escape" && self.state.detail {
            self.state.detail = false;
            self.focus.focus(w, cx);
            self.show_selection();
        } else if key == "escape"
            && let Some(back) = cx.try_global::<RootBack>()
        {
            (back.0)();
        } else if key == "f" && event.keystroke.modifiers.control {
            self.state.detail = false;
            self.field.focus_handle(cx).focus(w, cx);
        } else if self.focus.is_focused(w) {
            match key {
                "up" | "down" => {
                    self.state.list.step(if key == "up" { -1 } else { 1 });
                    self.show_selection();
                }
                "enter" if !self.state.list.is_empty() => self.state.detail = true,
                _ => return,
            }
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        row()
            .gap(px(9.))
            .flex_none()
            .child(art::logo(27.))
            .child(ui.caption("本机"))
            .child(
                ui.section_heading(self.state.snap.local_name.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .child(
                ui.button(
                    "theme",
                    if ui.ink == LIGHT.ink {
                        "深色"
                    } else {
                        "浅色"
                    },
                    Quiet,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let next = if current(cx).ink == LIGHT.ink {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    };
                    cx.set_global(next);
                    cx.refresh_windows();
                })),
            )
    }
}

impl Render for DevicePage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = current(cx);
        let width = f32::from(w.viewport_size().width);
        let wide = width >= 740.;
        let height = f32::from(w.viewport_size().height);
        let short = height < 510.;
        let single_detail = !wide && self.state.detail && self.state.list.current().is_some();
        let pad = if wide && !short { 24. } else { 10. };
        let mut content =
            row()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .gap(px(if short { 10. } else { 16. }));
        if !single_detail {
            content = content.child(self.browser(wide, short, cx));
        }
        if wide || single_detail {
            content = content.child(self.detail(wide, short, cx));
        }
        let page = column()
            .id("device-page")
            .role(Role::Group)
            .aria_label("设备")
            .size_full()
            .min_h_0()
            .gap(px(if short { 6. } else { 14. }))
            .p(px(pad))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .when(height >= 300., |page| page.child(self.header(cx)))
            .child(content);
        let mut root = column()
            .relative()
            .size_full()
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .when_some(self.font, |el, font| el.font_family(font))
            .child(page);
        if let Some(pairing) = self
            .state
            .snap
            .pairing
            .as_ref()
            .filter(|_| !self.state.closed)
        {
            root = root.child(self.pair_dialog(pairing, width, height, cx));
        } else if let Some(review) = &self.state.review {
            root = root.child(self.dialog(review, width, height, cx));
        } else if let Some((text, _)) = &self.notice {
            root = root.child(
                row()
                    .absolute()
                    .bottom(px(24.))
                    .w_full()
                    .justify_center()
                    .child(
                        ui.text(text.clone())
                            .max_w(px(width - 24.))
                            .id("notice")
                            .role(Role::Status)
                            .aria_label(text.clone())
                            .rounded(px(12.))
                            .bg(rgb(ui.ink))
                            .text_color(rgb(ui.surface))
                            .px(px(18.))
                            .py(px(10.))
                            .shadow_md(),
                    ),
            );
        }
        root
    }
}
