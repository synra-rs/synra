use super::*;

impl Workspace {
    pub(super) fn device_name(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let mut card = column()
            .gap(px(12.))
            .child(
                ui.text(lang.text("设备名称", "Device name"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(ui.caption(lang.text(
                "其他设备在局域网发现和配对时会看到这个名称。",
                "Other devices see this name during discovery and pairing.",
            )));
        if snapshot.name_overridden {
            return card
                .child(ui.text(snapshot.local_name.clone()).truncate())
                .child(ui.status(
                    lang.text("启动配置指定 · 只读", "Set at startup · Read-only"),
                    Tone::Neutral,
                ));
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
                        ui.button(
                            "edit-name",
                            lang.text("修改名称", "Rename"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        };
        if self.settings.saving.is_some() {
            return card.child(ui.status(lang.text("正在保存…", "Saving…"), Tone::Neutral));
        }
        let conflict = edit.baseline != snapshot.local_name;
        let leaving = self.settings.destination.is_some();
        let draft = edit.field.read(cx).draft();
        let can_save = !conflict && draft.is_some() && edit.dirty(cx);
        card = card
            .child(edit.field.clone())
            .child(ui.caption(crate::localized!(
                lang,
                "最多 {} 个 UTF-8 字节  ·  Ctrl + S 保存",
                "Up to {} UTF-8 bytes  ·  Ctrl + S to save",
                Host::NAME_BYTES
            )));
        if conflict {
            card = card.child(
                row()
                    .gap(px(10.))
                    .child(ui.status(lang.text("名称已更新", "Name changed"), Tone::Warning))
                    .child(
                        ui.caption(snapshot.local_name.clone())
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        ui.button(
                            "reload-name",
                            lang.text("载入新名称", "Load new name"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.edit_name(w, cx))),
                    ),
            );
        } else if let Some(message) = &self.settings.error {
            card = card.child(ui.status(message.clone(), Tone::Warning));
        }
        if leaving {
            card = card.child(ui.text(lang.text(
                "名称尚未保存，离开设置前要保存吗？",
                "Save the new name before leaving settings?",
            )));
        }
        card.child(self.profile_controls(can_save, cx))
    }

    pub(super) fn profile_controls(&self, can_save: bool, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let leaving = self.settings.destination.is_some();
        let save = ui
            .button(
                "save-name",
                if leaving {
                    lang.text("保存并离开", "Save and leave")
                } else {
                    lang.text("保存", "Save")
                },
                if can_save {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Disabled
                },
            )
            .when(can_save, |button| {
                button.on_click(cx.listener(|this, _, w, cx| this.save_profile(w, cx)))
            });
        row()
            .gap(px(10.))
            .when(leaving, |row| {
                row.child(
                    ui.button(
                        "stay-settings",
                        lang.text("继续编辑", "Keep editing"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.continue_edit(w, cx))),
                )
            })
            .child(div().flex_1())
            .child(
                ui.button(
                    "discard-name",
                    if leaving {
                        lang.text("放弃并离开", "Discard and leave")
                    } else {
                        lang.text("取消", "Cancel")
                    },
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.discard_setting(w, cx))),
            )
            .child(save)
    }
}
