use super::*;
use synra_host::Theme;

impl Workspace {
    pub(super) fn theme_controls(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let crate::Source::Live(_, slot) = &self.source else {
            return div();
        };
        let Some(host) = slot.get() else { return div() };
        let selected = host.theme();
        let locked = host.theme_overridden();
        let busy = self.theme.saving.is_some();
        let choices = [
            (Theme::System, lang.text("跟随系统", "System")),
            (Theme::Light, lang.text("浅色", "Light")),
            (Theme::Dark, lang.text("深色", "Dark")),
        ];
        let hint = if locked {
            lang.text(
                "由 SYNRA_THEME 指定，当前会话只读",
                "Set by SYNRA_THEME for this session",
            )
        } else if busy {
            lang.text("正在保存…", "Saving…")
        } else if selected == Theme::System && self.theme.system_dark {
            lang.text("当前系统使用深色", "System appearance is dark")
        } else if selected == Theme::System {
            lang.text("当前系统使用浅色", "System appearance is light")
        } else {
            ""
        };
        ui.setting(lang.text("外观", "Appearance"), hint).child(
            ui.choice_bar()
                .w(px(286.))
                .when(self.layout.width < 540., |bar| bar.w_full())
                .children(choices.map(|(mode, label)| {
                    let active = mode == selected;
                    ui.choice(format!("theme-{mode:?}"), label, active, !locked && !busy)
                        .flex_1()
                        .when(!locked && !busy && !active, |el| {
                            el.on_click(
                                cx.listener(move |this, _, _, cx| this.choose_theme(mode, cx)),
                            )
                        })
                })),
        )
    }
}
