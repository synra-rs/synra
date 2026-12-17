mod detail;
mod pairing;

use crate::{art, model::Filter, workspace::Workspace};
use gpui::{Context, Div, FontWeight, Role, Window, div, prelude::*, px, rgb, uniform_list};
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

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let filters = [
            (Filter::All, "全部"),
            (Filter::Paired, "已配对"),
            (Filter::Seen, "未配对"),
            (Filter::Blocked, "已屏蔽"),
        ];
        row().gap(px(4.)).children(filters.map(|(filter, label)| {
            button(label, label, option(self.devices.filter == filter)).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.devices.set_filter(filter);
                    this.show_selection();
                    cx.notify();
                },
            ))
        }))
    }

    fn device_row(&self, device: &DeviceCard, cx: &mut Context<Self>) -> Div {
        let id = device.device_id;
        let selected = self.devices.is_selected(id);
        let (label, tone) = trust(device);
        let name = device.display_name.clone();
        div().h(px(ROW_HEIGHT)).px(px(10.)).pb(px(6.)).child(
            row()
                .id(format!("device-{id}"))
                .role(Role::ListBoxOption)
                .aria_label(format!("{name} · {} · {label}", device.platform))
                .aria_selected(selected)
                .size_full()
                .cursor_pointer()
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(SURFACE))
                .px(px(12.))
                .gap(px(12.))
                .when(selected, |el| {
                    el.bg(rgb(0x221a38))
                        .border_color(rgb(0x574486))
                        .aria_active_descendant()
                })
                .when(!selected, |el| el.hover(|s| s.bg(rgb(RAISED))))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.devices.select(id);
                    this.copied = None;
                    this.list_focus.focus(w, cx);
                    cx.notify();
                }))
                .child(art::thumbnail(&device.platform))
                .child(
                    column()
                        .min_w_0()
                        .flex_1()
                        .gap(px(3.))
                        .child(text(name).truncate().font_weight(FontWeight::MEDIUM))
                        .child(caption(device.platform.clone()).truncate()),
                )
                .child(status(label, tone)),
        )
    }

    fn browser(&self, cx: &mut Context<Self>) -> Div {
        let list = uniform_list(
            "device-rows",
            self.devices.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| this.devices.at(i).map(|card| this.device_row(card, cx)))
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let count = self.devices.len();
        let mut content = panel().flex_1().min_w_0().child(
            column()
                .p(px(20.))
                .gap(px(14.))
                .child(
                    row()
                        .gap(px(10.))
                        .child(title("设备"))
                        .child(caption(if count == self.devices.total() {
                            format!("{count} 台")
                        } else {
                            format!("{count} / {} 台", self.devices.total())
                        }))
                        .child(div().flex_1())
                        .child(
                            button(
                                "refresh",
                                if self.live.starting {
                                    "启动中"
                                } else if self.live.snapshot.is_some() {
                                    "扫描设备"
                                } else if self.loading() {
                                    "取消读取"
                                } else {
                                    "刷新"
                                },
                                ButtonStyle::Primary,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                        ),
                )
                .child(self.field.clone())
                .child(self.filters(cx)),
        );
        if let Some(error) = &self.error {
            content = content.child(
                text(error.clone())
                    .text_color(rgb(DANGER))
                    .px(px(18.))
                    .truncate(),
            );
        }
        if count == 0 {
            let message = if self.loading() {
                "正在读取设备…"
            } else if self.error.is_some() {
                "请检查错误信息后重试"
            } else if self.live.snapshot.is_some() && self.devices.total() == 0 {
                "请在同一局域网的另一台设备上打开 Synra"
            } else if self.devices.total() == 0 {
                "暂无设备记录"
            } else {
                "没有符合条件的设备"
            };
            return content.child(row().flex_1().justify_center().child(caption(message)));
        }
        content.child(
            div()
                .id("devices-list")
                .role(Role::ListBox)
                .aria_label("设备列表")
                .track_focus(&self.list_focus)
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(rgb(SURFACE))
                .focus_visible(|s| s.border_color(rgb(PRIMARY)))
                .rounded(px(10.))
                .overflow_hidden()
                .mb(px(6.))
                .child(list),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let help = if self.preview.is_some() {
            "Esc  返回设备"
        } else {
            "Ctrl + F  搜索      ↑ ↓  切换设备"
        };
        root.child(
            row()
                .h(px(48.))
                .flex_none()
                .justify_between()
                .child(caption(help))
                .child(
                    caption(
                        self.live
                            .snapshot
                            .as_ref()
                            .and_then(|snapshot| snapshot.notice.clone())
                            .unwrap_or_else(|| "Tab  切换焦点".into()),
                    )
                    .truncate(),
                ),
        )
    }
}
