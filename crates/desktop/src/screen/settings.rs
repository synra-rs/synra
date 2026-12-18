//! Profile details and edits for the running host only.
mod theme;
use super::*;
use synra_host::{Host, Snapshot, diagnostics::CAPACITY};

fn health(ui: &Palette, snapshot: &Snapshot) -> Div {
    let library = &snapshot.plugins;
    let receiving = snapshot
        .transfers
        .iter()
        .filter(|row| row.status.active())
        .count();
    let plugins = if library.error.is_some() {
        ui.status("插件列表读取失败", Tone::Warning)
    } else if !library.ready {
        ui.status("插件加载中", Tone::Neutral)
    } else {
        let active = library
            .installed
            .iter()
            .filter(|plugin| plugin.active)
            .count();
        let failed = library
            .installed
            .iter()
            .filter(|plugin| plugin.failure.is_some())
            .count();
        if failed == 0 {
            ui.status(
                format!("运行中 {active} / {} 个插件", library.installed.len()),
                Tone::Neutral,
            )
        } else {
            ui.status(
                format!("{active} 个运行中  ·  {failed} 个插件异常"),
                Tone::Warning,
            )
        }
    };
    row()
        .gap(px(10.))
        .child(ui.status(
            format!("已配对 {} 台", snapshot.paired_count),
            Tone::Neutral,
        ))
        .child(ui.status(format!("接收任务 {receiving} 项"), Tone::Neutral))
        .child(plugins)
}

impl Workspace {
    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let Some(snapshot) = self.live.snapshot.as_deref() else {
            return self.home(cx);
        };
        if let Some(log) = &self.settings.diagnostics {
            return panel(ui)
                .flex_1()
                .p(px(20.))
                .gap(px(16.))
                .child(
                    row()
                        .gap(px(12.))
                        .child(title(ui, "运行诊断"))
                        .child(
                            ui.caption(format!(
                                "仅本次运行  ·  最多 {CAPACITY} 条  ·  不记录名称、路径或输入内容"
                            ))
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                        )
                        .child(
                            ui.button("back-settings", "返回设置", ButtonStyle::Quiet)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.close_diagnostics(w, cx)),
                                ),
                        ),
                )
                .child(health(ui, snapshot))
                .child(log.clone());
        }
        let page =
            column()
                .gap(px(20.))
                .p(px(24.))
                .child(
                    row()
                        .gap(px(10.))
                        .child(title(ui, "本机设置"))
                        .child(ui.status("当前资料", Tone::Accent))
                        .child(div().flex_1())
                        .child(ui.caption(format!("Synra  {}", env!("CARGO_PKG_VERSION")))),
                )
                .child(self.theme_controls(cx))
                .child(div().h(px(1.)).bg(rgb(ui.line)))
                .child(self.device_name(snapshot, cx))
                .child(div().h(px(1.)).bg(rgb(ui.line)))
                .child(
                    column()
                        .gap(px(9.))
                        .child(ui.text("设备 ID").font_weight(FontWeight::SEMIBOLD))
                        .child(ui.caption(snapshot.local_id.to_string()))
                        .child(ui.caption(format!(
                            "已配对 {} 台设备  ·  改名不会改变设备 ID 或已有配对。",
                            snapshot.paired_count
                        ))),
                )
                .when(self.settings.editor.is_none(), |el| {
                    el.child(div().h(px(1.)).bg(rgb(ui.line))).child(
                        row()
                            .gap(px(12.))
                            .child(
                                column()
                                    .flex_1()
                                    .gap(px(8.))
                                    .child(ui.text("运行诊断").font_weight(FontWeight::SEMIBOLD))
                                    .child(ui.caption(
                                        "查看本次运行的宿主事件，可按级别筛选、复制或导出。",
                                    )),
                            )
                            .child(
                                ui.button("open-log", "查看事件", ButtonStyle::Quiet)
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.open_diagnostics(w, cx)),
                                    ),
                            ),
                    )
                });
        panel(ui).flex_1().child(
            div()
                .id("settings-scroll")
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .child(page),
        )
    }

    fn device_name(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let mut card = column()
            .gap(px(12.))
            .child(ui.text("设备名称").font_weight(FontWeight::SEMIBOLD))
            .child(ui.caption("其他设备在局域网发现和配对时会看到这个名称。"));
        if snapshot.name_overridden {
            return card
                .child(ui.text(snapshot.local_name.clone()).truncate())
                .child(ui.status("启动配置指定 · 只读", Tone::Neutral));
        }
        let Some(edit) = &self.settings.editor else {
            return card.child(
                row()
                    .gap(px(12.))
                    .child(
                        ui.text(snapshot.local_name.clone())
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        ui.button("edit-name", "修改名称", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        };
        if self.settings.saving.is_some() {
            return card.child(ui.status("正在保存…", Tone::Neutral));
        }
        let conflict = edit.baseline != snapshot.local_name;
        let leaving = self.settings.destination.is_some();
        let draft = edit.field.read(cx).draft();
        let can_save = !conflict && draft.is_some() && edit.dirty(cx);
        card = card.child(edit.field.clone()).child(ui.caption(format!(
            "最多 {} 个 UTF-8 字节  ·  Ctrl + S 保存",
            Host::NAME_BYTES
        )));
        if conflict {
            card = card.child(
                row()
                    .gap(px(10.))
                    .child(ui.status("名称已更新", Tone::Warning))
                    .child(
                        ui.caption(snapshot.local_name.clone())
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        ui.button("reload-name", "载入新名称", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        } else if let Some(message) = &self.settings.error {
            card = card.child(ui.status(message.clone(), Tone::Warning));
        }
        if leaving {
            card = card.child(ui.text("名称尚未保存，离开设置前要保存吗？"));
        }
        let save = ui
            .button(
                "save-name",
                if leaving { "保存并离开" } else { "保存" },
                if can_save {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Disabled
                },
            )
            .when(can_save, |button| {
                button.on_click(cx.listener(|this, _, w, cx| this.save_name(w, cx)))
            });
        card.child(
            row()
                .gap(px(10.))
                .when(leaving, |row| {
                    row.child(
                        ui.button("stay-settings", "继续编辑", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.continue_edit(w, cx))),
                    )
                })
                .child(div().flex_1())
                .child(
                    ui.button(
                        "discard-name",
                        if leaving { "放弃并离开" } else { "取消" },
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.discard_name(w, cx))),
                )
                .child(save),
        )
    }
}
