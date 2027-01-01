//! Host-owned approval. Never place the commit action under the reveal button.
use super::*;
use synra_host::{ActionPrompt, PointerPhase, ReviewAction};

impl Workspace {
    pub(super) fn approval_panel(
        &self,
        prompt: &ActionPrompt,
        snapshot: &Snapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let id = prompt.id;
        let selection = prompt.action == ReviewAction::ReadSelection;
        let keys = prompt.action == ReviewAction::SimulateKeys;
        let app = prompt.action == ReviewAction::OpenApplication;
        let (heading, reveal, confirm, warning) = if app {
            (
                lang.text("启动应用请求", "Start an app"),
                lang.text("核对应用", "Review app"),
                lang.text("启动一次", "Start once"),
                lang.text(
                    "请核对本机程序路径。应用更新后需要重新登记。",
                    "Check the local path. Register the app again after updates.",
                ),
            )
        } else if selection {
            (
                lang.text("共享选区请求", "Share a selection"),
                lang.text("在本机预览选区", "Preview locally"),
                lang.text("共享一次", "Share once"),
                lang.text(
                    "预览会读取原窗口的一段单行选区。确认后插件可读取并发送下方文字。连接未加密，切勿共享敏感信息。",
                    "Preview reads one selected line from the original window. Sharing lets the plugin read and send this text. The connection is unencrypted. Keep sensitive text private.",
                ),
            )
        } else if keys {
            (
                lang.text("快捷键请求", "Shortcut request"),
                lang.text("核对窗口和按键", "Review shortcut"),
                lang.text("切回并发送一次", "Switch back and send once"),
                lang.text(
                    "仅在信任原窗口和内容时确认。请松开按键，发送时不要切换窗口。粘贴可能提交命令。",
                    "Trust the original window and its contents before approving. Release keys and keep focus steady. Pasting may run commands.",
                ),
            )
        } else if prompt.action == ReviewAction::OpenUrl {
            (
                lang.text("打开网页请求", "Open a link"),
                lang.text("核对网址", "Review URL"),
                lang.text("打开一次", "Open once"),
                lang.text(
                    "请核对目标网站。打开后浏览器会连接该网站。",
                    "Verify the destination. Opening connects your browser to this site.",
                ),
            )
        } else {
            (
                lang.text("剪贴板请求", "Clipboard request"),
                lang.text("查看内容", "Review text"),
                lang.text("写入一次", "Write once"),
                lang.text("写入会覆盖本机剪贴板。", "Writing replaces your clipboard."),
            )
        };
        let review = self
            .live
            .approval
            .text
            .as_ref()
            .filter(|r| &r.prompt == prompt);
        let blocked = snapshot
            .pointer
            .as_ref()
            .is_some_and(|p| p.phase != PointerPhase::Ended);
        let busy = self.command_pending();
        let reading = self.live.approval.busy();
        let disabled = blocked || busy || reading || prompt.expires <= std::time::Instant::now();
        let mut body = column()
            .id(format!("approval-body-{id}"))
            .min_h_0()
            .flex_1()
            .gap(px(9.))
            .overflow_y_scroll()
            .child(ui.text(prompt.device.clone()).truncate().flex_none())
            .child(ui.caption(prompt.peer.to_string()).flex_none())
            .child(ui.caption(prompt.plugin.id.to_string()).flex_none())
            .child(ui.caption(lang.text(
                "连接未加密，设备 ID 无法证明身份。请与发送人核对。",
                "Unencrypted connection. Device IDs do not prove identity. Verify with the sender.",
            )).flex_none())
            .child(ui.caption(warning).text_color(rgb(ui.warn)).flex_none());
        if blocked {
            body = body.child(ui.text(lang.text(
                "请先结束远程指针会话。",
                "End remote pointer control first.",
            )));
        } else if reading && selection {
            body = body.child(ui.text(lang.text(
                "正在读取原窗口选区… 仍可拒绝。",
                "Reading the selection… You can still decline.",
            )));
        } else if let Some(review) = review {
            let bytes = review.text.len();
            let label = if let Some(origin) = &review.origin {
                body = body
                    .child(ui.caption(if selection || keys {
                        lang.text(
                            "原窗口和程序路径（仅本机可见）",
                            "Original window and path (local only)",
                        )
                    } else if app {
                        lang.text("本机应用", "Local app")
                    } else {
                        lang.text("目标网站", "Destination")
                    }))
                    .child(
                        ui.text(origin.to_string())
                            .font_weight(FontWeight::SEMIBOLD)
                            .w_full()
                            .whitespace_normal()
                            .flex_none(),
                    );
                if selection {
                    crate::localized!(
                        lang,
                        "将共享以下选区 · {bytes} 字节",
                        "Share this selection · {bytes} bytes"
                    )
                } else if keys {
                    lang.text(
                        "快捷键（Meta 为 Windows 键）",
                        "Shortcut (Meta is the Windows key)",
                    )
                    .to_owned()
                } else if app {
                    lang.text("程序路径（仅本机可见）", "Path (local only)")
                        .to_owned()
                } else {
                    crate::localized!(lang, "完整网址 · {bytes} 字节", "Full URL · {bytes} bytes")
                }
            } else if keys {
                lang.text("测试快捷键", "Test shortcut").to_owned()
            } else {
                crate::localized!(lang, "写入内容 · {bytes} 字节", "Text · {bytes} bytes")
            };
            body = body.child(ui.caption(label).flex_none()).child(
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
                "预览只在本机显示，超时自动取消。",
                "Previews stay on this device. The request expires automatically.",
            )));
        }

        let decline = ui
            .button(
                format!("approval-decline-{id}"),
                lang.text("拒绝", "Decline"),
                if busy {
                    ButtonStyle::Disabled
                } else {
                    ButtonStyle::Quiet
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.command_pending() {
                    this.live.approval.clear();
                    this.host_command(move |host| host.decline_action(id), cx);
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
                        ui.button(format!("approval-approve-{id}"), confirm, style)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if w.is_window_active() && w.visibility().is_visible() {
                                    this.accept_approval(id, cx);
                                }
                            })),
                    ),
                )
                .child(row().child(decline))
        } else {
            row().justify_between().child(decline).child(
                ui.button(format!("approval-review-{id}"), reveal, style)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if w.is_window_active() && w.visibility().is_visible() {
                            this.open_approval(id, cx);
                        }
                    })),
            )
        };
        panel(ui)
            .p(px(20.))
            .gap(px(14.))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .child(title(ui, heading))
                    .children(self.live.approval.countdown(id)),
            )
            .child(body)
            .child(actions.flex_none())
    }
}
