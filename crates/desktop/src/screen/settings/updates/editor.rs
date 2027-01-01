use super::*;

impl Workspace {
    pub(super) fn sources_editor(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let Some(edit) = self.settings.source_edit() else {
            return div();
        };
        let policy = match library.policy {
            None => lang.text(
                "所有插件共用这些来源。后台更新已关闭。",
                "These sources apply to all plugins. Background updates are off.",
            ),
            Some(UpdatePolicy::NotifyOnly) => lang.text(
                "后台检查会向这些来源发送所有已安装插件的 ID，发现更新时仅通知。",
                "Background checks send all installed plugin IDs to these sources. Updates only trigger notifications.",
            ),
            Some(UpdatePolicy::AutoMinor | UpdatePolicy::AutoAll) => lang.text(
                "后台检查会向这些来源发送所有已安装插件的 ID，并按设置自动升级符合条件的插件。",
                "Background checks send all installed plugin IDs to these sources and automatically install eligible updates under your policy.",
            ),
            Some(_) => lang.text(
                "所有插件共用这些来源。请核对当前后台更新策略。",
                "These sources apply to all plugins. Review your background update policy.",
            ),
        };
        let mut body = column()
            .gap(px(14.))
            .child(
                ui.text(lang.text("按优先级填写来源", "Sources in priority order"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(ui.caption(policy))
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
        body = body.child(edit.field.clone()).child(
            column()
                .flex_none()
                .h(px(46.))
                .id("source-problem")
                .overflow_y_scroll()
                .when_some(self.settings.error.as_ref(), |el, err| {
                    el.child(ui.caption(err.clone()).text_color(rgb(ui.danger)))
                }),
        );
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
