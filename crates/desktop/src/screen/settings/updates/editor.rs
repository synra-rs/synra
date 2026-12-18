use super::*;

impl Workspace {
    pub(super) fn sources_editor(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let Some(edit) = self.settings.source_edit() else {
            return div();
        };
        let mut body = column()
            .gap(px(14.))
            .child(
                ui.text(lang.text("按优先级填写来源", "Sources in priority order"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(ui.caption(lang.text(
                "空格分隔，留空可清除。仅本机回环地址允许 HTTP。",
                "Separate with spaces. Leave blank to clear. HTTP is allowed only on loopback.",
            )))
            .child(
                ui.caption("https://registry.example.org   static:https://cdn.example.org/plugins"),
            );
        if self.settings.saving.is_some() {
            return body.child(ui.status(lang.text("保存中…", "Saving…"), Tone::Neutral));
        }
        let conflict = !library.ready || edit.baseline != library.sources;
        let leaving = self.settings.destination.is_some();
        let save = !conflict && edit.dirty(cx) && edit.field.read(cx).valid_text().is_some();
        body = body.child(edit.field.clone());
        if conflict {
            body = body.child(
                ui.text(lang.text(
                    "来源已变化，请放弃草稿后重新核对。",
                    "Sources changed. Discard this draft and review the saved sources.",
                ))
                .text_color(rgb(ui.warn)),
            );
        }
        if leaving {
            body = body.child(
                ui.text(lang.text("离开前保存来源吗？", "Save your sources before leaving?")),
            );
        }
        body.child(self.draft_controls(save, cx))
    }
}
