use super::*;
use crate::workspace::Field;

impl Workspace {
    pub(super) fn audit_retention(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let maximum = synra_host::MAX_AUDIT_DAYS;
        let current_days = snapshot.plugins.audit_days;
        let description = match current_days {
            Some(days) => {
                crate::localized!(lang, "当前保留 {days} 天", "Currently kept for {days} days")
            }
            None => lang
                .text(
                    "设置无效，已暂停自动清理",
                    "Invalid retention. Cleanup paused",
                )
                .to_owned(),
        };
        let label = Field::Retention.label(lang);
        let mut card = column()
            .gap(px(12.))
            .child(ui.text(label).font_weight(FontWeight::SEMIBOLD));
        let Some(edit) = &self.settings.editor else {
            return card.child(
                row()
                    .gap(px(10.))
                    .child(ui.caption(description).flex_1())
                    .when(!self.live.recovery.plugins_paused(), |el| {
                        el.child(
                            ui.button(
                                "edit-retention",
                                lang.text("修改保留期", "Change retention"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.edit_profile(Field::Retention, w, cx)
                            })),
                        )
                    }),
            );
        };
        if self.settings.saving.is_some() {
            return card.child(ui.caption(lang.text("正在保存…", "Saving…")));
        }
        let conflict = !edit.current(snapshot);
        let value = edit
            .field
            .read(cx)
            .draft()
            .and_then(synra_host::rules::audit_days);
        let removes_history = edit.valid(cx)
            && value.is_some_and(|next| synra_host::rules::shortens_retention(current_days, next));
        card = card
            .max_w(px(620.))
            .child(ui.caption(description))
            .child(ui.text(lang.text(
                "适用于本资料的所有插件。",
                "Applies to every plugin in this profile.",
            )))
            .child(
                row()
                    .gap(px(12.))
                    .child(div().w(px(108.)).child(edit.field.clone()))
                    .child(ui.caption(crate::localized!(
                        lang,
                        "天 · 1 到 {maximum} 之间的整数",
                        "days · whole numbers from 1 to {maximum}"
                    ))),
            )
            .when(removes_history && !conflict, |el| {
                el.child(
                    ui.text(lang.text(
                        "保存后将永久删除超过新保留期的审计记录，无法撤销。",
                        "Saving permanently deletes audit entries older than the new limit.",
                    ))
                    .text_color(rgb(ui.warn)),
                )
            });
        if conflict {
            card = card.child(
                row()
                    .gap(px(12.))
                    .child(ui.status(
                        lang.text("保留设置已变化", "Retention changed"),
                        Tone::Warning,
                    ))
                    .when(snapshot.plugins.ready, |el| {
                        el.child(
                            ui.button(
                                "reload-retention",
                                lang.text("载入当前设置", "Reload"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.edit_profile(Field::Retention, w, cx)
                            })),
                        )
                    }),
            );
        } else if let Some(message) = &self.settings.error {
            card = card.child(ui.status(message.clone(), Tone::Warning));
        }
        let can_save = !conflict && edit.valid(cx) && edit.dirty(cx);
        if self.settings.destination.is_some() {
            card = card.child(ui.text(lang.text(
                "离开前保存审计保留天数？",
                "Save audit retention before leaving?",
            )));
        }
        card.child(self.draft_controls(can_save, cx))
    }
}
