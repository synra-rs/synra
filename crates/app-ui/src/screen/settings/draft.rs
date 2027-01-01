//! Shared actions for device name, audit retention and plugin sources.
use super::*;

impl Workspace {
    pub(super) fn draft_controls(&self, can_save: bool, cx: &mut Context<Self>) -> Div {
        let sources = self.settings.source_edit().is_some();
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let leaving = self.settings.destination.is_some();
        let save = ui
            .button(
                if sources { "save-sources" } else { "save-name" },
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
            .on_click(cx.listener(|this, _, w, cx| {
                this.save_action(&crate::workspace::actions::SaveSettings, w, cx)
            }));
        row()
            .gap(px(10.))
            .when(leaving, |row| {
                row.child(
                    ui.button(
                        if sources {
                            "stay-sources"
                        } else {
                            "stay-settings"
                        },
                        lang.text("继续编辑", "Keep editing"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.continue_edit(w, cx))),
                )
            })
            .child(div().flex_1())
            .child(
                ui.button(
                    if sources {
                        "cancel-sources"
                    } else {
                        "discard-name"
                    },
                    if leaving {
                        lang.text("放弃并离开", "Discard and leave")
                    } else {
                        lang.text("取消", "Cancel")
                    },
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.discard_draft(w, cx))),
            )
            .child(save)
    }
}
