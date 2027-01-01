//! Revealing and copying are separate actions. A URL is displayed as plain text.
use super::*;

impl Workspace {
    pub(crate) fn toggle_share(&mut self, id: RequestId, cx: &mut Context<Self>) {
        if self
            .external_request()
            .is_some_and(|request| request.id == id && matches!(request.target, Target::Share(_)))
        {
            self.expanded_share = (self.expanded_share != Some(id)).then_some(id);
            cx.notify();
        }
    }

    pub(crate) fn take_visible_share(
        &mut self,
        id: RequestId,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if self.expanded_share != Some(id) || self.stopping() {
            return None;
        }
        let Source::Live(_, slot) = &self.source else {
            return None;
        };
        let open = slot.opens.take(id);
        self.refresh_open(cx);
        match open?.target {
            Target::Share(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn link_banner(
        &self,
        id: RequestId,
        content: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let revealed = self.expanded_share == Some(id);
        let dismiss = ui
            .button(
                format!("share-dismiss-{id}"),
                lang.text("忽略", "Dismiss"),
                ButtonStyle::Quiet,
            )
            .on_click(cx.listener(move |this, _, w, cx| this.resolve_open(id, false, w, cx)));
        let Some(content) = content else {
            return row()
                .justify_between()
                .py(px(8.))
                .child(ui.status(
                    lang.text("无法识别 Synra 链接", "Unsupported Synra link"),
                    Tone::Warning,
                ))
                .child(dismiss);
        };

        let actions = row()
            .flex_wrap()
            .gap(px(8.))
            .child(ui.status(lang.text("外部分享", "Shared text"), Tone::Accent))
            .child(div().flex_1())
            .when(revealed, |row| {
                row.child(
                    ui.button(
                        format!("share-copy-{id}"),
                        lang.text("复制全文", "Copy all"),
                        ButtonStyle::Primary,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(text) = this.take_visible_share(id, cx) {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        }
                    })),
                )
            })
            .child(dismiss)
            .child(
                ui.button(
                    format!("share-reveal-{id}"),
                    if revealed {
                        lang.text("收起", "Hide")
                    } else {
                        lang.text("查看", "Show")
                    },
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_share(id, cx))),
            );
        column()
            .flex_none()
            .py(px(8.))
            .gap(px(6.))
            .child(actions)
            .when(revealed, |banner| {
                banner.child(
                    div()
                        .id(format!("shared-text-{id}"))
                        .bg(rgb(ui.surface))
                        .rounded(px(8.))
                        .p(px(10.))
                        .max_h(px(104.))
                        .overflow_y_scroll()
                        .role(gpui::Role::Label)
                        .aria_label(content.clone())
                        .child(ui.text(content)),
                )
            })
    }
}
