//! Host activity uses authoritative pending work and this run's retained results.
use synra_host::Snapshot;

use super::*;

impl Workspace {
    pub(super) fn home(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let Some(snapshot) = &self.live.snapshot else {
            return panel(ui)
                .flex_1()
                .gap(px(18.))
                .items_center()
                .justify_center()
                .child(art::logo(ui))
                .child(ui.text(self.error.clone().unwrap_or_else(|| {
                    lang.text("正在启动设备服务…", "Starting device services…")
                        .into()
                })))
                .when(!self.live.starting, |panel| {
                    panel.child(
                        ui.button(
                            "retry",
                            lang.text("重新启动", "Retry"),
                            ButtonStyle::Primary,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    )
                });
        };
        let side = if let Some(pairing) = &snapshot.pairing {
            self.pairing_prompt(panel(ui).p(px(22.)).gap(px(14.)), pairing, cx)
        } else {
            devices(snapshot, cx)
        };
        div()
            .flex()
            .min_h_0()
            .flex_1()
            .gap(px(18.))
            .child(self.activity(snapshot, cx))
            .child(side.w(px(322.)).flex_none())
    }

    fn activity(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let tasks = &snapshot.transfers;
        let active = tasks.iter().filter(|task| task.status.active()).count();
        let mut body = panel(ui).flex_1().min_w_0().p(px(22.)).gap(px(16.)).child(
            row()
                .gap(px(10.))
                .child(title(ui, lang.text("接收任务", "Incoming transfers")))
                .child(div().flex_1())
                .when(active > 0, |el| {
                    el.child(ui.status(
                        crate::localized!(lang, "{active} 项处理中", "In progress · {active}"),
                        Tone::Accent,
                    ))
                }),
        );
        if let Some(error) = &self.error {
            body = body.child(ui.text(error.clone()).text_color(rgb(ui.danger)));
        }
        if tasks.is_empty() {
            return body.child(standby(ui, snapshot, lang));
        }
        let feed = column()
            .id("transfers")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .gap(px(12.))
            .children(
                tasks
                    .iter()
                    .filter(|task| task.status.active())
                    .map(|task| self.transfer_card(task, cx)),
            )
            .when(active < tasks.len(), |feed| {
                feed.child(
                    row()
                        .gap(px(10.))
                        .py(px(5.))
                        .child(
                            ui.text(lang.text("最近活动", "Recent activity"))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(ui.caption(lang.text("本次运行", "This session"))),
                )
            })
            .children(
                tasks
                    .iter()
                    .filter(|task| !task.status.active())
                    .map(|task| {
                        super::transfer::history(
                            task,
                            !self.live.recovery.plugins_paused()
                                && !self.plugins.busy()
                                && snapshot.plugins.review.is_none(),
                            cx,
                        )
                    }),
            );
        body.child(feed)
    }
}

fn standby(ui: &Palette, snapshot: &Snapshot, lang: synra_host::Language) -> Div {
    let (heading, hint) = if snapshot.paired_count == 0 {
        (
            lang.text("连接你的第一台设备", "Connect your first device"),
            lang.text(
                "在同一局域网内打开 Synra，进入设备页核对配对码。",
                "Open Synra on the same network. Compare the codes on the Devices page.",
            ),
        )
    } else {
        (
            lang.text("暂无接收任务", "No incoming transfers"),
            lang.text(
                "收到附件请求后，你可以在这里核对来源并决定是否接收。",
                "When someone sends a file, check the sender here before accepting.",
            ),
        )
    };
    column()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .pb(px(30.))
        .child(
            row()
                .gap(px(10.))
                .mb(px(12.))
                .child(art::thumbnail(ui, "desktop"))
                .child(link(ui))
                .child(art::logo(ui))
                .child(link(ui))
                .child(art::thumbnail(ui, "android")),
        )
        .child(
            ui.text(heading)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(18.)),
        )
        .child(ui.caption(hint).text_center())
        .when(
            snapshot.paired_count > 0
                && snapshot.plugins.ready
                && snapshot.plugins.installed.is_empty(),
            |el| {
                el.child(
                    ui.caption(lang.text(
                        "按 Ctrl + 3 选择本地插件包，添加设备之间可用的功能。",
                        "Press Ctrl + 3 to install a local plugin for your devices.",
                    ))
                    .text_center(),
                )
            },
        )
}

fn link(ui: &Palette) -> Div {
    row().gap(px(5.)).children(
        [ui.line, ui.muted, ui.lilac, ui.primary]
            .map(|ink| div().size(px(4.)).rounded_full().bg(rgb(ink))),
    )
}

fn metric(ui: &Palette, value: usize, label: &str) -> Div {
    column()
        .gap(px(3.))
        .flex_1()
        .child(
            ui.text(value.to_string())
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(28.)),
        )
        .child(ui.caption(label.to_owned()))
}

fn devices(snapshot: &Snapshot, cx: &mut Context<Workspace>) -> Div {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    let mut body = panel(ui)
        .p(px(22.))
        .gap(px(18.))
        .child(
            ui.text(lang.text("设备概况", "Devices"))
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            row()
                .child(metric(
                    ui,
                    snapshot.nearby.len(),
                    lang.text("附近可见", "Nearby"),
                ))
                .child(metric(
                    ui,
                    snapshot.paired_count,
                    lang.text("已配对", "Paired"),
                )),
        )
        .child(div().h(px(1.)).bg(rgb(ui.line)));
    if snapshot.devices.is_empty() {
        body = body.child(art::illustration(ui, "desktop")).child(
            ui.caption(lang.text("尚未发现其他设备", "No other devices found"))
                .text_center(),
        );
    } else {
        for card in snapshot.devices.iter().take(4) {
            let (label, tone) = trust(card, lang);
            body = body.child(
                row()
                    .gap(px(10.))
                    .child(art::thumbnail(ui, &card.platform))
                    .child(
                        column()
                            .min_w_0()
                            .flex_1()
                            .gap(px(4.))
                            .child(ui.text(card.display_name.clone()).truncate())
                            .child(ui.caption(if snapshot.nearby.contains(&card.device_id) {
                                lang.text("附近可见", "Nearby")
                            } else {
                                lang.text("暂未发现", "Out of range")
                            })),
                    )
                    .child(ui.status(label, tone)),
            );
        }
    }
    body.child(div().flex_1()).child(
        ui.button(
            "manage-devices",
            lang.text("管理设备", "Manage devices"),
            ButtonStyle::Selected,
        )
        .on_click(cx.listener(|this, _, window, cx| this.navigate(Page::Devices, window, cx))),
    )
}
