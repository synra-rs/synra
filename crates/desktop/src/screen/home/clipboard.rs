//! Host-owned approval. Never place the commit action under the reveal button.
use super::*;
use synra_host::{ClipboardPrompt, PointerPhase};

impl Workspace {
    pub(super) fn clipboard_panel(
        &self,
        prompt: &ClipboardPrompt,
        snapshot: &Snapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let id = prompt.id;
        let review = self
            .live
            .clipboard
            .text
            .as_ref()
            .filter(|r| &r.prompt == prompt);
        let blocked = snapshot
            .pointer
            .as_ref()
            .is_some_and(|p| p.phase != PointerPhase::Ended);
        let busy = self.command_pending();
        let disabled = blocked || busy || self.live.clipboard.busy();
        let mut body = column()
            .id(format!("clipboard-body-{id}"))
            .min_h_0()
            .flex_1()
            .gap(px(9.))
            .overflow_y_scroll()
            .child(ui.text(prompt.device.clone()).truncate().flex_none())
            .child(ui.caption(prompt.peer.to_string()).flex_none())
            .child(ui.caption(prompt.plugin.id.to_string()).flex_none())
            .child(ui.caption(lang.text(
                "连接未加密，设备 ID 无法证明身份。请与发送人核对。写入会覆盖本机剪贴板。",
                "Unencrypted connection. Device IDs do not prove identity. Verify with the sender. Writing replaces your clipboard.",
            )).flex_none());
        if blocked {
            body = body.child(ui.text(lang.text(
                "请先结束远程指针会话。",
                "End remote pointer control first.",
            )));
        } else if let Some(review) = review {
            let bytes = review.text.len();
            body = body
                .child(ui.caption(crate::localized!(
                    lang,
                    "写入内容 · {bytes} 字节",
                    "Text · {bytes} bytes"
                )))
                .child(
                    ui.text(review.text.to_string())
                        .w_full()
                        .flex_none()
                        .whitespace_normal()
                        .bg(rgb(ui.raised))
                        .rounded(px(8.))
                        .p(px(10.)),
                );
        } else {
            body = body.child(ui.caption(lang.text(
                "请求在 30 秒后失效。查看内容不会写入。",
                "Expires after 30 seconds. Reviewing leaves the clipboard unchanged.",
            )));
        }

        let decline = ui
            .button(
                format!("clipboard-decline-{id}"),
                lang.text("拒绝", "Decline"),
                if busy {
                    ButtonStyle::Disabled
                } else {
                    ButtonStyle::Quiet
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.command_pending() {
                    this.live.clipboard.clear();
                    this.host_command(move |host| host.decline_clipboard(id), cx);
                }
            }));
        let style = if disabled {
            ButtonStyle::Disabled
        } else {
            ButtonStyle::Primary
        };
        let actions = if review.is_some() && !blocked {
            column()
                .gap(px(8.))
                .child(
                    row().justify_end().child(
                        ui.button(
                            format!("clipboard-approve-{id}"),
                            lang.text("写入一次", "Write once"),
                            style,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if w.is_window_active() && w.visibility().is_visible() {
                                this.accept_clipboard(id, cx);
                            }
                        })),
                    ),
                )
                .child(row().child(decline))
        } else {
            row().justify_between().child(decline).child(
                ui.button(
                    format!("clipboard-review-{id}"),
                    lang.text("查看内容", "Review text"),
                    style,
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    if w.is_window_active() && w.visibility().is_visible() {
                        this.open_clipboard(id, cx);
                    }
                })),
            )
        };
        panel(ui)
            .p(px(20.))
            .gap(px(14.))
            .child(title(ui, lang.text("剪贴板请求", "Clipboard request")))
            .child(body)
            .child(actions.flex_none())
    }
}
