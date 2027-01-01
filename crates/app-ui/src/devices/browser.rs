use super::*;
use gpui::{ClickEvent, Stateful, uniform_list};
use synra_ui::{ActionMenu, MenuEntry};

fn status(group: Filter) -> (&'static str, Tone) {
    match group {
        Filter::Paired => ("已配对", Tone::Good),
        Filter::Nearby => ("附近", Tone::Accent),
        Filter::Blocked => ("已屏蔽", Tone::Warning),
        _ => ("曾见", Tone::Neutral),
    }
}

/// The live desktop browser and pilot use exactly the same row visuals and semantics.
pub fn device_row(
    ui: &Palette,
    device: &DeviceCard,
    selected: bool,
    subtitle: String,
    label: &'static str,
    tone: Tone,
) -> Stateful<Div> {
    let name = device.display_name.clone();
    ui.option_row(
        format!("device-{}", device.device_id),
        format!("{name} · {} · {label}", device.platform),
        selected,
        true,
    )
    .child(art::thumbnail(ui, &device.platform))
    .child(
        column()
            .min_w_0()
            .flex_1()
            .gap(px(3.))
            .child(ui.text(name).truncate().font_weight(FontWeight::MEDIUM))
            .child(ui.caption(subtitle).truncate()),
    )
    .child(ui.status(label, tone))
}

impl DevicePage {
    fn item(&self, device: &DeviceCard, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let id = device.device_id;
        let group = self.state.snap.device_group(device);
        let (label, tone) = status(group);
        let subtitle = if device.online {
            "已连接"
        } else if device.platform == "android" {
            "Android"
        } else {
            "电脑"
        };
        let item = device_row(
            ui,
            device,
            self.state.list.is_selected(id),
            subtitle.into(),
            label,
            tone,
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            this.state.list.select(id);
            this.state.detail = true;
            this.focus.focus(w, cx);
            cx.notify();
        }))
        .on_aux_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
            if event.is_middle_click() && group == Filter::Seen {
                this.review(Some((id, Filter::Seen)), w, cx);
            }
        }));
        div().h(px(68.)).pb(px(4.)).child(item)
    }

    fn menu(&self, cx: &mut Context<Self>) -> ActionMenu {
        let clear = MenuEntry::new(
            "清空失效",
            cx.listener(|this, _, w, cx| this.review(None, w, cx)),
        )
        .destructive()
        .enabled(self.state.can_edit() && self.state.snap.seen_devices().next().is_some());
        ActionMenu::new("device-actions".into(), "更多设备操作", vec![clear])
    }

    pub(super) fn browser(&self, wide: bool, short: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let count = self.state.list.len();
        let scan = self.state.snap.scan;
        let retry = self.state.snap.devices_unavailable();
        let bar = row()
            .gap(px(6.))
            .when(!short, |el| {
                el.child(ui.section_heading("我的设备"))
                    .child(ui.caption(format!("{count} 台")))
                    .child(div().flex_1())
            })
            .when(short, |el| {
                el.child(div().flex_1().min_w_0().child(self.field.clone()))
            })
            .child(
                ui.button(
                    "scan",
                    if retry {
                        "重试读取"
                    } else if scan.is_some() {
                        "取消扫描"
                    } else {
                        "扫描设备"
                    },
                    if self.state.busy() { Disabled } else { Primary },
                )
                .h(px(42.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let command = if retry {
                        Command::Retry
                    } else {
                        scan.map_or(Command::Scan, Command::CancelScan)
                    };
                    this.dispatch(command, cx)
                })),
            )
            .child(self.menu(cx));
        let filters = [
            (Filter::All, "全部"),
            (Filter::Paired, "已配对"),
            (Filter::Nearby, "附近"),
            (Filter::Seen, "曾见"),
            (Filter::Blocked, "已屏蔽"),
        ];
        let choices = ui
            .choice_bar()
            .flex_none()
            .children(filters.into_iter().map(|(filter, label)| {
                ui.choice(label, label, self.state.list.filter == filter, true)
                    .px(px(3.))
                    .h(px(38.))
                    .flex_grow(1.)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.state.list.set_filter(filter);
                        this.state.detail = false;
                        this.focus.focus(w, cx);
                        this.show_selection();
                        cx.notify();
                    }))
            }));
        let panel = ui
            .panel()
            .min_w_0()
            .flex_1()
            .p(px(if wide && !short { 18. } else { 10. }))
            .gap(px(if short { 6. } else { 12. }))
            .child(bar)
            .when(!short, |el| el.child(self.field.clone()))
            .child(choices);
        if count == 0 {
            let message = if retry {
                "无法读取设备，请重试"
            } else if self.state.list.total() > 0 {
                "没有符合条件的设备"
            } else if scan.is_some() {
                "正在扫描附近设备…"
            } else {
                "在同一局域网内打开另一台设备上的 Synra"
            };
            return panel.child(ui.empty_state(message));
        }
        let list = uniform_list(
            "device-rows",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| this.state.list.at(i).map(|d| this.item(d, cx)))
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        panel.child(
            div()
                .id("devices-list")
                .debug_selector(|| "device-list".into())
                .role(Role::ListBox)
                .aria_label("设备列表")
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(list),
        )
    }

    pub(super) fn detail(&self, wide: bool, short: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let mut panel = ui
            .panel()
            .min_w_0()
            .p(px(if short { 10. } else { 18. }))
            .gap(px(if short { 6. } else { 14. }))
            .when(wide, |p| p.w(px(310.)))
            .when(!wide, |p| p.flex_1());
        let Some(card) = self.state.list.current() else {
            return panel.child(ui.empty_state("请选择设备"));
        };
        let id = card.device_id;
        let group = self.state.snap.device_group(card);
        let (label, tone) = status(group);
        if !wide {
            panel = panel.child(row().child(ui.button("back", "返回列表", Quiet).on_click(
                cx.listener(|this, _, w, cx| {
                    this.state.detail = false;
                    this.focus.focus(w, cx);
                    this.show_selection();
                    cx.notify();
                }),
            )));
        }
        let gap = px(if short { 5. } else { 14. });
        let info = column()
            .gap(gap)
            .items_center()
            .when(!short, |el| el.child(art::illustration(ui, &card.platform)))
            .child(
                ui.section_heading(card.display_name.clone())
                    .text_size(px(22.)),
            )
            .child(ui.status(label, tone))
            .child(
                column()
                    .when(!short, |el| el.mt(px(6.)))
                    .gap(gap)
                    .w_full()
                    .pt(gap)
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .child(ui.setting(
                        "平台",
                        if card.platform == "android" {
                            "Android"
                        } else {
                            "电脑"
                        },
                    ))
                    .child(ui.setting(
                        "连接状态",
                        if card.online {
                            "已连接"
                        } else if group == Filter::Nearby {
                            "附近可见"
                        } else {
                            "未连接"
                        },
                    ))
                    .child(ui.caption("设备 ID"))
                    .child(ui.text(id.to_string()).text_size(px(12.))),
            );
        panel = panel.child(
            info.id("detail-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll(),
        );
        let (label, style) = match group {
            Filter::Nearby => ("发起配对", Primary),
            Filter::Paired => ("解除配对", Quiet),
            Filter::Blocked => ("解除屏蔽", Quiet),
            Filter::Seen => ("移除曾见记录", Quiet),
            Filter::All => return panel,
        };
        let enabled = self.state.can_edit();
        panel.child(
            ui.button(
                "device-action",
                label,
                if enabled { style } else { Disabled },
            )
            .debug_selector(|| "device-action".into())
            .h(px(44.))
            .on_click(cx.listener(move |this, _, w, cx| {
                if !this.state.list.is_selected(id) {
                    return;
                }
                if group == Filter::Nearby {
                    this.dispatch(Command::Pair(PairingAction::Start(id)), cx);
                } else {
                    this.review(Some((id, group)), w, cx)
                }
            })),
        )
    }
}
