use super::*;

impl Workspace {
    pub(super) fn receipt_controls(
        &self,
        lang: Language,
        tray: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let Some(snapshot) = &self.live.snapshot else {
            return div();
        };
        let enabled = snapshot.notify_on_receive();
        let alerts = &self.system.receipts;
        let (label, tone) = if !enabled {
            (lang.text("已关闭", "Off"), Tone::Neutral)
        } else if !tray {
            (lang.text("等待托盘", "Needs tray"), Tone::Warning)
        } else if alerts.send_failed {
            (
                lang.text("上次提醒失败", "Last alert failed"),
                Tone::Warning,
            )
        } else {
            (lang.text("已开启", "On"), Tone::Good)
        };
        let detail = lang.text(
            "仅当前资料。普通文件保存后通过托盘提醒，隐藏文件名。关闭提醒仍需确认接收。",
            "This profile only. Tray alerts hide filenames. Turning them off keeps approval prompts.",
        );
        let action = if enabled {
            lang.text("关闭提醒", "Turn off")
        } else {
            lang.text("开启提醒", "Turn on")
        };
        column()
            .gap(px(6.))
            .child(
                row()
                    .gap(px(14.))
                    .child(section(
                        ui,
                        lang.text("文件接收提醒", "File received alerts"),
                        detail,
                    ))
                    .child(ui.status(label, tone))
                    .when_else(
                        alerts.saving(),
                        |el| el.child(ui.caption(lang.text("保存中…", "Saving…"))),
                        |el| {
                            el.child(
                                ui.button("toggle-receipts", action, ButtonStyle::Quiet)
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.focus_page(w, cx);
                                        this.set_receipt_alerts(!enabled, cx);
                                    })),
                            )
                        },
                    ),
            )
            .when(alerts.save_failed, |el| {
                el.child(
                    ui.caption(lang.text(
                        "未能保存提醒设置，请检查资料目录权限后重试。",
                        "Could not save alerts. Check profile permissions and retry.",
                    ))
                    .text_color(rgb(ui.warn)),
                )
            })
    }
}
