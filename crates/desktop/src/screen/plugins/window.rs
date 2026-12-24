//! A standalone plugin has no management sidebar, global search, or device commands.
use super::*;

impl Workspace {
    pub(crate) fn guest_window(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let root = column()
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .size_full()
            .p(px(22.))
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .track_focus(&self.plugin_focus)
            .on_key_down(cx.listener(Self::guest_key));
        let Some((snapshot, card, session)) = self.guest_binding() else {
            return root.child(ui.caption(lang.text("页面已关闭", "Page closed")));
        };
        if self.guest.as_ref().is_some_and(|guest| !guest.active) {
            return root.items_center().justify_center().child(
                ui.caption(lang.text("返回此窗口以继续", "Return to this window to resume")),
            );
        }
        let root = self.transfer_banner(root, cx);
        if let Some(inbox) = &self.live.inbox {
            return root.child(self.inbox_panel(inbox, cx));
        }
        let mut area = panel(ui).flex_1().gap(px(14.)).p(px(20.));
        if let Some(error) = &self.plugins.error {
            area = area.child(
                ui.text(error.clone())
                    .text_color(rgb(ui.danger))
                    .max_h(px(68.))
                    .overflow_hidden(),
            );
        }
        if let Some(notice) = &self.plugins.notice {
            area = area.child(ui.text(notice.clone()).text_color(rgb(ui.lilac)));
        }
        if let Some(key) = &self.plugins.choosing {
            area = area.child(self.sync_panel(snapshot, key, cx));
        } else if let Some(choice) = &self.plugins.file {
            area = area.child(file::confirmation(
                card,
                choice.id,
                &choice.value,
                &choice.scroll,
                self.accepts_file(&choice.value),
                cx,
            ));
        } else {
            if let Some(entry) = &card.navigation.inbox {
                area = area.child(
                    row().child(
                        ui.button(
                            "plugin-inbox",
                            crate::screen::shortcut_label(entry),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.browse_inbox(crate::live::inbox::Browse::First, w, cx)
                        })),
                    ),
                );
            }
            area = area.child(self.surface(card, session, window, cx));
        }
        root.child(area)
    }
}
