use gpui::{Role, uniform_list};

use super::*;
use crate::model::Filter;

impl Workspace {
    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let live = matches!(self.source, crate::Source::Live(..));
        let filters = [
            (Filter::All, lang.text("全部", "All")),
            (Filter::Paired, lang.text("已配对", "Paired")),
            (Filter::Nearby, lang.text("附近", "Nearby")),
            (
                Filter::Seen,
                if live {
                    lang.text("曾见", "Seen")
                } else {
                    lang.text("未配对", "Unpaired")
                },
            ),
            (Filter::Blocked, lang.text("已屏蔽", "Blocked")),
        ];
        row().flex_wrap().gap(px(4.)).children(
            filters
                .into_iter()
                .filter(|(filter, _)| live || *filter != Filter::Nearby)
                .map(|(filter, label)| {
                    ui.button(label, label, option(self.devices.filter == filter))
                        .px(px(8.))
                        .text_size(px(13.))
                        .h(px(32.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.devices.set_filter(filter);
                            this.show_selection();
                            cx.notify();
                        }))
                }),
        )
    }

    fn device_row(&self, device: &DeviceCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let id = device.device_id;
        let selected = self.devices.is_selected(id);
        let (label, tone) = trust(device, lang);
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
                .border_color(rgb(ui.surface))
                .px(px(12.))
                .gap(px(12.))
                .when(selected, |el| {
                    el.bg(rgb(ui.row_hover))
                        .border_color(rgb(ui.primary))
                        .aria_active_descendant()
                })
                .when(!selected, |el| el.hover(|s| s.bg(rgb(ui.raised))))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.devices.select(id);
                    this.copied = None;
                    this.list_focus.focus(w, cx);
                    cx.notify();
                }))
                .child(art::thumbnail(ui, &device.platform))
                .child(
                    column()
                        .min_w_0()
                        .flex_1()
                        .gap(px(3.))
                        .child(ui.text(name).truncate().font_weight(FontWeight::MEDIUM))
                        .child(ui.caption(device.platform.clone()).truncate()),
                )
                .child(ui.status(label, tone)),
        )
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let lang = crate::language::language(cx);
        let scan = self.live.snapshot.as_ref().and_then(|s| s.scan);
        let retry = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| s.devices_unavailable());
        let label = if retry {
            lang.text("重试读取", "Retry")
        } else if self.live.starting {
            lang.text("启动中", "Starting")
        } else if scan.is_some() {
            lang.text("取消扫描", "Cancel scan")
        } else if self.live.snapshot.is_some() {
            lang.text("扫描设备", "Scan")
        } else if self.loading() {
            lang.text("取消读取", "Cancel")
        } else {
            lang.text("刷新", "Refresh")
        };
        let style = if scan.is_some() {
            ButtonStyle::Selected
        } else {
            ButtonStyle::Primary
        };
        current(cx)
            .button("refresh", label, style)
            .on_click(cx.listener(move |this, _, _, cx| {
                if retry {
                    this.host_command(synra_host::Host::retry_devices, cx);
                } else if let Some(request) = scan {
                    this.host_command(
                        move |host| {
                            host.cancel_scan(request).map_err(|_| {
                                anyhow::anyhow!(
                                    "{}",
                                    lang.text(
                                        "未能取消本次扫描，请核对当前扫描状态。",
                                        "Could not cancel this scan. Check its current status."
                                    )
                                )
                            })
                        },
                        cx,
                    );
                } else if this.live.snapshot.as_ref().is_none_or(|s| s.scan.is_none()) {
                    this.refresh(cx);
                }
            }))
    }

    pub(super) fn browser(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let list = uniform_list(
            "device-rows",
            self.devices.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                #[cfg(feature = "smoke")]
                if let Some(rows) = &mut this.measured_rows {
                    rows.extend(range.clone());
                }
                range
                    .filter_map(|i| this.devices.at(i).map(|card| this.device_row(card, cx)))
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let count = self.devices.len();
        let scan = self.live.snapshot.as_ref().and_then(|s| s.scan);
        let mut content = panel(ui).flex_1().min_w_0().child(
            column()
                .p(px(20.))
                .gap(px(14.))
                .child(
                    row()
                        .gap(px(10.))
                        .child(title(ui, lang.text("设备列表", "Device list")).text_size(px(18.)))
                        .child(ui.caption(if count == self.devices.total() {
                            crate::localized!(lang, "{count} 台", "{count} total")
                        } else {
                            crate::localized!(
                                lang,
                                "{count} / {} 台",
                                "{count} of {}",
                                self.devices.total()
                            )
                        }))
                        .child(div().flex_1())
                        .child(self.refresh_button(cx)),
                )
                .child(self.field.clone())
                .child(self.filters(cx)),
        );
        if let Some(error) = self
            .error
            .as_deref()
            .or_else(|| self.devices.action_error())
        {
            content = content.child(
                ui.text(error.to_owned())
                    .text_color(rgb(ui.danger))
                    .px(px(18.))
                    .truncate(),
            );
        }
        if count == 0 {
            let message = if self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.devices_unavailable())
            {
                lang.text(
                    "设备资料读取失败，请重试",
                    "Could not load devices. Try again.",
                )
            } else if self.loading() {
                lang.text("正在读取设备…", "Loading devices…")
            } else if self.error.is_some() {
                lang.text("请检查错误信息后重试", "Check the error and try again.")
            } else if scan.is_some() && self.devices.total() == 0 {
                lang.text("正在扫描设备…", "Scanning for devices…")
            } else if self.live.snapshot.is_some() && self.devices.total() == 0 {
                lang.text(
                    "请在同一局域网的另一台设备上打开 Synra",
                    "Open Synra on another device on this network.",
                )
            } else if self.devices.total() == 0 {
                lang.text("暂无设备记录", "No devices yet")
            } else {
                lang.text("没有符合条件的设备", "No matching devices")
            };
            return content.child(row().flex_1().justify_center().child(ui.caption(message)));
        }
        content.child(
            div()
                .id("devices-list")
                .role(Role::ListBox)
                .aria_label(lang.text("设备列表", "Device list"))
                .track_focus(&self.list_focus)
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(rgb(ui.surface))
                .focus_visible(|s| s.border_color(rgb(ui.primary)))
                .rounded(px(10.))
                .overflow_hidden()
                .mb(px(6.))
                .child(list),
        )
    }
}
