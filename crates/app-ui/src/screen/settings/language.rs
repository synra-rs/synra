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
        let hint = if locked {
            lang.text(
                "由 SYNRA_LOCALE 指定，当前会话只读",
                "Set by SYNRA_LOCALE for this session",
            )
        } else if busy {
            lang.text("正在保存…", "Saving…")
        } else if selected == Locale::System {
            lang.text("当前使用简体中文", "Using English")
        } else {
            ""
        };
        ui.setting(lang.text("语言", "Language"), hint)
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
