//! Host activity uses authoritative pending work and this run's retained results.
mod approval;
mod favorites;
mod guide;
mod inbox;
mod overview;
use crate::model::home::Guide;
use synra_host::Snapshot;

use super::*;

impl Workspace {
    pub(super) fn show_overview(&self) -> bool {
        self.live.inbox.is_none()
            && self.live.snapshot.as_ref().is_some_and(|s| {
                s.transfers.is_empty() && s.pairing.is_none() && s.approval.is_none()
            })
    }

    pub(super) fn home(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let Some(snapshot) = &self.live.snapshot else {
            return panel(ui)
                .flex_1()
                .gap(px(18.))
                .items_center()
                .justify_center()
                .child(art::logo(44.))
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
        if self.show_overview() {
            return self.overview(snapshot, short, cx);
        }
        let side = if let Some(pairing) = &snapshot.pairing {
            self.pairing_prompt(panel(ui).p(px(22.)).gap(px(14.)), pairing, cx)
        } else if let Some(prompt) = &snapshot.approval {
            self.approval_panel(prompt, snapshot, cx)
        } else {
            let pinned = self.home_model.favorite_count() > 0;
            if pinned {
                column()
                    .min_h_0()
                    .gap(px(14.))
                    .child(devices(snapshot, true, cx))
                    .child(self.favorites(&snapshot.plugins, short, cx))
            } else {
                devices(snapshot, false, cx)
            }
        };
        div()
            .flex()
            .min_h_0()
            .flex_1()
            .gap(px(18.))
            .child(self.activity(snapshot, cx))
            .child(side.w(px(302.)).flex_none())
    }

    fn activity(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        if let Some(inbox) = &self.live.inbox {
            return self.inbox_panel(inbox, cx);
        }
        let tasks = &snapshot.transfers;
        let active = snapshot.inbox_stats().active;
        let mut body = panel(ui).flex_1().min_w_0().p(px(22.)).gap(px(16.)).child(
            row()
                .gap(px(10.))
                .child(title(ui, lang.text("接收任务", "Incoming transfers")).text_size(px(18.)))
                .child(div().flex_1())
                .when(active == 0, |el| {
                    el.child(
                        ui.button(
                            "open-inbox",
                            lang.text("收件箱", "Inbox"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.browse_inbox(crate::live::inbox::Browse::First, w, cx)
                        })),
                    )
                })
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
            return body.child(self.guidance(snapshot, true, cx));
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
                    .map(|task| super::transfer::history(task, cx)),
            );
        let show_guide = active == 0
            && snapshot.pairing.is_none()
            && !matches!(self.home_model.guide, Guide::Ready | Guide::Waiting);
        body.child(feed)
            .when(show_guide, |it| it.child(self.guidance(snapshot, true, cx)))
    }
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

fn devices(snapshot: &Snapshot, compact: bool, cx: &mut Context<Workspace>) -> Div {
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
        .when_else(
            snapshot.devices_unavailable(),
            |it| it.child(ui.caption(lang.text("暂时无法读取设备", "Cannot load devices"))),
            |it| {
                it.child(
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
            },
        )
        .child(div().h(px(1.)).bg(rgb(ui.line)));
    if compact {
        body = body.flex_none().p(px(16.)).gap(px(10.));
    } else if snapshot.devices_unavailable() {
        body = body.child(art::illustration(ui, "desktop"));
    } else if snapshot.devices.is_empty() {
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
    body.when(!compact, |el| el.child(div().flex_1())).child(
        ui.button(
            "manage-devices",
            lang.text("管理设备", "Manage devices"),
            ButtonStyle::Selected,
        )
        .on_click(cx.listener(|this, _, window, cx| this.navigate(Page::Devices, window, cx))),
    )
}
