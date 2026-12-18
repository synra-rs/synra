//! Profile details and edits for the running host only.
use super::*;
use synra_host::{Host, Snapshot};

impl Workspace {
    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let Some(snapshot) = self.live.snapshot.as_deref() else {
            return self.home(cx);
        };
        let page = column()
            .gap(px(20.))
            .p(px(24.))
            .child(
                row()
                    .gap(px(10.))
                    .child(title("本机设置"))
                    .child(status("当前资料", Tone::Accent))
                    .child(div().flex_1())
                    .child(caption(format!("Synra  {}", env!("CARGO_PKG_VERSION")))),
            )
            .child(self.device_name(snapshot, cx))
            .child(div().h(px(1.)).bg(rgb(LINE)))
            .child(
                column()
                    .gap(px(9.))
                    .child(text("设备 ID").font_weight(FontWeight::SEMIBOLD))
                    .child(caption(snapshot.local_id.to_string()))
                    .child(caption(format!(
                        "已配对 {} 台设备  ·  改名不会改变设备 ID 或已有配对。",
                        snapshot.paired_count
                    ))),
            );
        panel().flex_1().child(
            div()
                .id("settings-scroll")
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .child(page),
        )
    }

    fn device_name(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let mut card = column()
            .gap(px(12.))
            .child(text("设备名称").font_weight(FontWeight::SEMIBOLD))
            .child(caption("其他设备在局域网发现和配对时会看到这个名称。"));
        if snapshot.name_overridden {
            return card
                .child(text(snapshot.local_name.clone()).truncate())
                .child(status("启动配置指定 · 只读", Tone::Neutral));
        }
        let Some(edit) = &self.settings.editor else {
            return card.child(
                row()
                    .gap(px(12.))
                    .child(
                        text(snapshot.local_name.clone())
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        button("edit-name", "修改名称", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        };
        if self.settings.saving.is_some() {
            return card.child(status("正在保存…", Tone::Neutral));
        }
        let conflict = edit.baseline != snapshot.local_name;
        let leaving = self.settings.destination.is_some();
        let draft = edit.field.read(cx).draft();
        let can_save = !conflict && draft.is_some() && edit.dirty(cx);
        card = card.child(edit.field.clone()).child(caption(format!(
            "最多 {} 个 UTF-8 字节  ·  Ctrl + S 保存",
            Host::NAME_BYTES
        )));
        if conflict {
            card = card.child(
                row()
                    .gap(px(10.))
                    .child(status("名称已更新", Tone::Warning))
                    .child(
                        caption(snapshot.local_name.clone())
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        button("reload-name", "载入新名称", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        } else if let Some(message) = &self.settings.error {
            card = card.child(status(message.clone(), Tone::Warning));
        }
        if leaving {
            card = card.child(text("名称尚未保存，离开设置前要保存吗？"));
        }
        let save = button(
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
                        button("stay-settings", "继续编辑", ButtonStyle::Quiet)
                            .on_click(cx.listener(|this, _, w, cx| this.continue_edit(w, cx))),
                    )
                })
                .child(div().flex_1())
                .child(
                    button(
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
