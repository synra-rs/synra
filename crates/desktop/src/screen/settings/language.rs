use super::*;
use synra_host::{Language, Locale};

impl Workspace {
    pub(super) fn language_controls(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let crate::Source::Live(_, slot) = &self.source else {
            return div();
        };
        let Some(host) = slot.get() else { return div() };
        let lang = crate::language::language(cx);
        let selected = host.locale();
        let locked = host.locale_overridden();
        let busy = self.language.saving.is_some();
        let choices = [
            (Locale::System, lang.text("跟随系统", "System")),
            (Locale::Fixed(Language::Chinese), "简体中文"),
            (Locale::Fixed(Language::English), "English"),
        ];
        let hint = if self.language.failed {
            lang.text(
                "无法保存，请检查资料目录后重试",
                "Could not save. Check the profile folder and try again.",
            )
        } else if locked {
            lang.text(
                "由 SYNRA_LOCALE 指定，当前会话只读",
                "Set by SYNRA_LOCALE for this session",
            )
        } else if busy {
            lang.text("正在保存…", "Saving…")
        } else if selected == Locale::System {
            lang.text(
                "当前使用简体中文，启动时读取系统语言",
                "Using English. System language is checked at startup.",
            )
        } else {
            lang.text(
                "插件可以读取当前语言",
                "Plugins can read the selected language.",
            )
        };
        row()
            .gap(px(6.))
            .child(
                column()
                    .gap(px(6.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        ui.text(lang.text("语言", "Language"))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(ui.caption(hint).truncate()),
            )
            .child(
                ui.choice_bar()
                    .w(px(286.))
                    .children(choices.map(|(mode, label)| {
                        let active = mode == selected;
                        ui.choice(
                            format!("language-{mode:?}"),
                            label,
                            active,
                            !locked && !busy,
                        )
                        .flex_1()
                        .when(!locked && !busy && !active, |el| {
                            el.on_click(
                                cx.listener(move |this, _, _, cx| this.choose_locale(mode, cx)),
                            )
                        })
                    })),
            )
    }
}
