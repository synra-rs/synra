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
            lang.text("宿主和插件共用此外观", "Shared by Synra and plugins")
        };
        row()
            .gap(px(6.))
            .child(
                column()
                    .gap(px(6.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        ui.text(lang.text("外观", "Appearance"))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        ui.caption(if self.theme.failed {
                            lang.text(
                                "未能保存主题，请检查资料目录",
                                "Could not save appearance. Check the profile folder.",
                            )
                        } else {
                            hint
                        })
                        .truncate(),
                    ),
            )
            .children(choices.map(|(mode, label)| {
                let active = mode == selected;
                let style = if active {
                    ButtonStyle::Selected
                } else if locked || busy {
                    ButtonStyle::Disabled
                } else {
                    ButtonStyle::Quiet
                };
                ui.button(format!("theme-{mode:?}"), label, style)
                    .aria_selected(active)
                    .when(!locked && !busy && !active, |el| {
                        el.on_click(cx.listener(move |this, _, _, cx| this.choose_theme(mode, cx)))
                    })
            }))
    }
}
