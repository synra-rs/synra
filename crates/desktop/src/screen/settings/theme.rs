use super::*;
use synra_host::Theme;

impl Workspace {
    pub(super) fn theme_controls(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let crate::Source::Live(_, slot) = &self.source else {
            return div();
        };
        let Some(host) = slot.get() else { return div() };
        let selected = host.theme();
        let locked = host.theme_overridden();
        let busy = self.theme.saving.is_some();
        let choices = [
            (Theme::System, "跟随系统"),
            (Theme::Light, "浅色"),
            (Theme::Dark, "深色"),
        ];
        let hint = if locked {
            "由 SYNRA_THEME 指定，当前会话只读"
        } else if busy {
            "正在保存…"
        } else if selected == Theme::System && self.theme.system_dark {
            "当前系统使用深色"
        } else if selected == Theme::System {
            "当前系统使用浅色"
        } else {
            "宿主和插件共用此外观"
        };
        row()
            .gap(px(6.))
            .child(
                column()
                    .gap(px(6.))
                    .flex_1()
                    .min_w_0()
                    .child(ui.text("外观").font_weight(FontWeight::SEMIBOLD))
                    .child(
                        ui.caption(self.theme.error.as_deref().unwrap_or(hint).to_owned())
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
