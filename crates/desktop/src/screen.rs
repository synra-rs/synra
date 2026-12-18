mod browser;
mod detail;
mod footer;
mod home;
#[cfg(windows)]
mod opening;
mod pairing;
mod plugins;
mod pointer;
mod recovery;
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

fn trust(card: &DeviceCard) -> (&'static str, Tone) {
    if card.blocked {
        ("已屏蔽", Tone::Warning)
    } else if card.paired {
        ("已配对", Tone::Good)
    } else {
        ("未配对", Tone::Neutral)
    }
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
        let ui = current(cx);
        let live = matches!(self.source, crate::Source::Live(..));
        let pending = self.live.snapshot.as_ref().map_or(0, |s| {
            s.transfers
                .iter()
                .filter(|row| row.status == synra_host::TransferState::Pending)
                .count()
        });
        let sample = matches!(self.source, crate::Source::Local(Catalog::Sample(_)));
        row()
            .h(px(78.))
            .flex_none()
            .gap(px(12.))
            .child(art::logo(ui))
            .child(title(ui, "Synra").mr(px(16.)))
            .when(live, |el| {
                let label = if pending > 0 {
                    format!("首页 · {pending} 待确认")
                } else {
                    "首页".to_owned()
                };
                el.child(
                    ui.button("home", label, option(self.page == Page::Home))
                        .track_focus(&self.home_focus)
                        .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Home, w, cx))),
                )
            })
            .child(
                ui.button("devices", "设备", option(self.page == Page::Devices))
                    .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Devices, w, cx))),
            )
            .when(live, |el| {
                el.child(
                    ui.button("plugins", "插件", option(self.page == Page::Plugins))
                        .track_focus(&self.plugin_focus)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.navigate(Page::Plugins, w, cx)),
                        ),
                )
                .child(
                    ui.button("settings", "设置", option(self.page == Page::Settings))
                        .track_focus(&self.settings_focus)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.navigate(Page::Settings, w, cx)),
                        ),
                )
            })
            .when(sample, |el| {
                el.child(
                    ui.button("preview", "插件预览", option(self.page == Page::Preview))
                        .track_focus(&self.preview_focus)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.navigate(Page::Preview, w, cx)),
                        ),
                )
            })
            .child(div().flex_1())
            .when_some(self.live.snapshot.as_ref(), |el, snapshot| {
                el.child(
                    ui.caption(format!("本机 · {}", snapshot.local_name))
                        .max_w(px(220.))
                        .truncate(),
                )
            })
            .child(ui.status(
                match &self.source {
                    crate::Source::Local(Catalog::Sample(_)) => "演示数据",
                    crate::Source::Local(_) => "只读快照",
                    crate::Source::Live(..) if self.live.starting => "正在启动",
                    crate::Source::Live(..) if self.live.snapshot.is_none() => "启动失败",
                    crate::Source::Live(config, _)
                        if config.network == synra_host::Network::Loopback =>
                    {
                        "本机回环"
                    }
                    crate::Source::Live(..) => "局域网",
                },
                Tone::Accent,
            ))
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = current(cx);
        #[cfg(windows)]
        if self.controls.as_ref().is_some_and(|c| c.signals.stopping()) {
            return column()
                .size_full()
                .items_center()
                .justify_center()
                .bg(rgb(ui.screen))
                .child(ui.caption("正在关闭设备服务…"));
        }
        let mut root = column()
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .size_full()
            .px(px(28.))
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .on_key_down(cx.listener(Self::key))
            .child(self.header(cx))
            .children(self.recovery_banner(cx));
        if let Some(banner) = self.pointer_banner(cx) {
            root = root.child(banner);
        }
        #[cfg(windows)]
        if matches!(self.source, crate::Source::Live(..)) {
            root = root.on_drop(cx.listener(|this, files: &gpui::ExternalPaths, _, cx| {
                this.drop_package(files.paths(), cx);
            }));
            root = root
                .children(self.drop_warning(cx))
                .children(self.open_banner(cx));
        }
        if self.page == Page::Home {
            root = root.child(self.home(cx));
        } else if self.page == Page::Settings {
            root = root.child(self.settings_page(cx));
        } else if self.page == Page::Plugins {
            root = root.child(self.plugin_page(cx));
        } else if let Some(preview) = &self.preview {
            root = root.child(preview.render(cx));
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
        root.child(self.footer(ui))
    }
}
