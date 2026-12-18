mod browser;
mod detail;
mod device_dialog;
mod event_dialog;
mod footer;
mod home;
#[cfg(windows)]
mod opening;
mod pairing;
mod plugins;
mod pointer;
mod recovery;
mod search;
mod settings;
mod transfer;

use crate::{
    art,
    workspace::{Page, Workspace},
};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use synra_host::{Catalog, DeviceCard};
use synra_ui::{ButtonStyle, Tone, column, palette::*, row};

pub const ROW_HEIGHT: f32 = 72.;

fn trust(card: &DeviceCard, lang: synra_host::Language) -> (&'static str, Tone) {
    if card.blocked {
        (lang.text("已屏蔽", "Blocked"), Tone::Warning)
    } else if card.paired {
        (lang.text("已配对", "Paired"), Tone::Good)
    } else {
        (lang.text("未配对", "Unpaired"), Tone::Neutral)
    }
}

fn modal_layer(modal: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(0x09071499))
        .occlude()
        .child(modal)
}

fn panel(ui: &Palette) -> Div {
    column()
        .min_h_0()
        .bg(rgb(ui.surface))
        .border_1()
        .border_color(rgb(ui.line))
        .rounded(px(16.))
}

fn title(ui: &Palette, value: impl Into<gpui::SharedString>) -> Div {
    ui.text(value)
        .text_size(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
}

fn option(selected: bool) -> ButtonStyle {
    if selected {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Quiet
    }
}

impl Workspace {
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let live = matches!(self.source, crate::Source::Live(..));
        let pending = self.live.snapshot.as_ref().map_or(0, |s| {
            s.transfers
                .iter()
                .filter(|row| row.status == synra_host::TransferState::Pending)
                .count()
                + usize::from(s.clipboard.is_some())
        });
        let sample = matches!(self.source, crate::Source::Local(Catalog::Sample(_)));
        row()
            .h(px(78.))
            .flex_none()
            .gap(px(12.))
            .child(art::logo(ui).flex_none())
            .child(title(ui, "Synra"))
            .when(live, |el| {
                el.child(
                    ui.button(
                        "search-everywhere",
                        if cfg!(target_os = "macos") {
                            lang.text("搜索  ⌘K", "Find  ⌘K")
                        } else {
                            lang.text("搜索  Ctrl+K", "Find  Ctrl+K")
                        },
                        if self.can_search() && !self.plugins.busy() {
                            ButtonStyle::Quiet
                        } else {
                            ButtonStyle::Disabled
                        },
                    )
                    .aria_label(lang.text("全局搜索", "Global search"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))),
                )
            })
            .when(live, |el| {
                let label = if pending > 0 {
                    crate::localized!(lang, "首页 · {pending} 待确认", "Home · {pending} pending")
                } else {
                    lang.text("首页", "Home").to_owned()
                };
                el.child(
                    ui.button("home", label, option(self.page == Page::Home))
                        .track_focus(&self.home_focus)
                        .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Home, w, cx))),
                )
            })
            .child(
                ui.button(
                    "devices",
                    lang.text("设备", "Devices"),
                    option(self.page == Page::Devices),
                )
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Devices, w, cx))),
            )
            .when(live, |el| {
                el.child(
                    ui.button(
                        "plugins",
                        lang.text("插件", "Plugins"),
                        option(self.page == Page::Plugins),
                    )
                    .track_focus(&self.plugin_focus)
                    .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Plugins, w, cx))),
                )
                .child(
                    ui.button(
                        "settings",
                        lang.text("设置", "Settings"),
                        option(self.page == Page::Settings),
                    )
                    .track_focus(&self.settings_focus)
                    .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Settings, w, cx))),
                )
            })
            .when(sample, |el| {
                el.child(
                    ui.button(
                        "preview",
                        lang.text("插件预览", "Preview"),
                        option(self.page == Page::Preview),
                    )
                    .track_focus(&self.preview_focus)
                    .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Preview, w, cx))),
                )
            })
            .child(div().flex_1())
            .when_some(self.live.snapshot.as_ref(), |el, snapshot| {
                el.child(
                    ui.caption(crate::localized!(
                        lang,
                        "本机 · {}",
                        "This device · {}",
                        snapshot.local_name
                    ))
                    .min_w_0()
                    .max_w(px(176.))
                    .truncate(),
                )
            })
            .child(ui.status(
                match &self.source {
                    crate::Source::Local(Catalog::Sample(_)) => lang.text("演示数据", "Demo"),
                    crate::Source::Local(_) => lang.text("只读快照", "Read-only snapshot"),
                    crate::Source::Live(..) if self.live.starting => {
                        lang.text("正在启动", "Starting")
                    }
                    crate::Source::Live(..) if self.live.snapshot.is_none() => {
                        lang.text("启动失败", "Startup failed")
                    }
                    crate::Source::Live(config, _)
                        if config.network == synra_host::Network::Loopback =>
                    {
                        lang.text("本机回环", "Loopback")
                    }
                    crate::Source::Live(..) => lang.text("局域网", "LAN"),
                },
                Tone::Accent,
            ))
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        #[cfg(windows)]
        if self.controls.as_ref().is_some_and(|c| c.signals.stopping()) {
            return column()
                .size_full()
                .items_center()
                .justify_center()
                .bg(rgb(ui.screen))
                .child(ui.caption(lang.text("正在关闭设备服务…", "Stopping device services…")));
        }
        if self.guest.is_some() {
            return self.guest_window(window, cx);
        }
        self.follow_device_focus(window, cx);
        if self.palette.is_some() && !self.can_search() {
            self.close_palette(window, cx);
        }
        let mut root = column()
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .size_full()
            .px(px(28.))
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .on_key_down(cx.listener(Self::key))
            .child(self.header(cx))
            .when_some(self.search_notice, |el, text| {
                el.child(ui.caption(text).text_color(rgb(ui.warn)))
            })
            .children(self.recovery_banner(cx));
        if let Some(banner) = self.pointer_banner(cx) {
            root = root.child(banner);
        }
        #[cfg(windows)]
        if matches!(self.source, crate::Source::Live(..)) {
            root = root.on_drop(cx.listener(|this, files: &gpui::ExternalPaths, _, cx| {
                if this.palette.is_none()
                    && this.live.confirm.is_none()
                    && this.settings.event.is_none()
                {
                    this.drop_package(files.paths(), cx);
                }
            }));
            root = root
                .children(self.drop_warning(cx))
                .children(self.open_banner(cx));
        }
        if self.page == Page::Home {
            root = root.child(self.home(window.viewport_size().height < px(706.), cx));
            if !self.home_model.marked_ready
                && self.live.snapshot.is_some()
                && let crate::Source::Live(_, slot) = &self.source
                && let Some(host) = slot.get()
            {
                self.home_model.marked_ready = true;
                let journal = host.diagnostics();
                window.on_next_frame(move |_, _| journal.mark_home_ready());
            }
        } else if self.page == Page::Settings {
            root = root.child(self.settings_page(window.viewport_size().height < px(706.), cx));
        } else if self.page == Page::Plugins {
            root = root.child(self.plugin_page(cx));
        } else if let Some(preview) = &self.preview {
            root = root.child(preview.render(window, cx));
        } else {
            root = root.child(
                div()
                    .flex()
                    .min_h_0()
                    .flex_1()
                    .gap(px(18.))
                    .child(self.browser(cx))
                    .child(self.detail(cx)),
            );
        }
        let root = root.child(self.footer(ui, lang));
        if let Some(dialog) = &self.live.confirm {
            return root.child(self.device_dialog(dialog, cx));
        }
        if let Some(dialog) = &self.settings.event {
            return root.child(self.event_dialog(dialog, cx));
        }
        if let Some(palette) = &mut self.palette {
            palette.painted = true;
            root.child(self.search_overlay(cx))
        } else {
            root
        }
    }
}
