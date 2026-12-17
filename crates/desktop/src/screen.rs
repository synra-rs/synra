mod browser;
mod detail;
mod footer;
mod pairing;

use crate::{art, workspace::Workspace};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use synra_host::{Catalog, DeviceCard};
use synra_ui::{ButtonStyle, Tone, button, caption, column, palette::*, row, status, text};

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

fn panel() -> Div {
    column()
        .min_h_0()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(LINE))
        .rounded(px(16.))
}

fn title(value: impl Into<gpui::SharedString>) -> Div {
    text(value)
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
        let preview = self.preview.is_some();
        let sample = matches!(self.source, crate::Source::Local(Catalog::Sample(_)));
        row()
            .h(px(78.))
            .flex_none()
            .gap(px(12.))
            .child(art::logo())
            .child(title("Synra").mr(px(16.)))
            .child(
                button("devices", "设备", option(!preview))
                    .on_click(cx.listener(|this, _, w, cx| this.switch(false, w, cx))),
            )
            .when(sample, |el| {
                el.child(
                    button("preview", "插件预览", option(preview))
                        .track_focus(&self.preview_focus)
                        .on_click(cx.listener(|this, _, w, cx| this.switch(true, w, cx))),
                )
            })
            .child(div().flex_1())
            .when_some(self.live.snapshot.as_ref(), |el, snapshot| {
                el.child(
                    caption(format!("本机 · {}", snapshot.local_name))
                        .max_w(px(220.))
                        .truncate(),
                )
            })
            .child(status(
                match &self.source {
                    crate::Source::Local(Catalog::Sample(_)) => "演示数据",
                    crate::Source::Local(_) => "只读快照",
                    crate::Source::Live(..) if self.live.starting => "正在启动",
                    crate::Source::Live(..) if self.live.snapshot.is_none() => "启动失败",
                    crate::Source::Live(..) => "局域网",
                },
                Tone::Accent,
            ))
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        if self.controls.as_ref().is_some_and(|c| c.signals.stopping()) {
            return column()
                .size_full()
                .items_center()
                .justify_center()
                .bg(rgb(SCREEN))
                .child(caption("正在关闭设备服务…"));
        }
        let mut root = column()
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .size_full()
            .px(px(28.))
            .bg(rgb(SCREEN))
            .text_color(rgb(INK))
            .on_key_down(cx.listener(Self::key))
            .child(self.header(cx));
        if let Some(preview) = &self.preview {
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
        root.child(self.footer())
    }
}
