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
        let can_save = !conflict && edit.valid(cx) && edit.dirty(cx);
        card = card
            .child(edit.field.clone())
            .child(ui.caption(crate::localized!(
                lang,
                "最多 {} 个 UTF-8 字节  ·  Ctrl + S 保存",
                "Up to {} UTF-8 bytes  ·  Ctrl + S to save",
                Host::NAME_BYTES
            )));
        if let Some(text) = edit.field.read(cx).draft()
            && synra_host::rules::device_name(text).is_err()
        {
            card = card.child(ui.status(
                lang.text("请检查设备名称和长度", "Check the name and length"),
                Tone::Warning,
            ));
        }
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
            card = card.child(
                ui.text(lang.text("离开前保存设备名称？", "Save the new name before leaving?")),
            );
        }
        card.child(self.draft_controls(can_save, cx))
    }
}
