//! Only host-owned information appears here. No guest subtree stays interactive.
use super::*;
use synra_host::FileChoice;

pub(super) fn confirmation(
    card: &PluginCard,
    request: synra_host::RequestId,
    file: &FileChoice,
    scroll: &gpui::ScrollHandle,
    online: bool,
    cx: &mut Context<Workspace>,
) -> Div {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    let decide = |id: &'static str, label: &'static str, style, send| {
        ui.button(id, label, style)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.resolve_file(request, send, window, cx);
            }))
    };
    let details = column()
        .gap(px(6.))
        .child(ui.caption(lang.text("请求插件", "Requested by")))
        .child(ui.text(card.key.id.to_string()))
        .child(ui.caption(lang.text("所选文件", "Selected file")))
        .child(ui.text(file.file_name().to_owned()).whitespace_normal())
        .child(ui.caption(super::super::transfer::bytes(file.size())))
        .child(ui.caption(lang.text(
            "仅允许本次发送。对方确认接收后才会传输文件内容。",
            "Approve this transfer only. File data is sent after the other device accepts.",
        )));
    outgoing::Outgoing {
        encrypted: true,
        heading: lang.text("确认发送文件", "Confirm file transfer"),
        peer: file.peer(),
        name: file.device_name(),
        details,
        online,
    }
    .render(
        scroll,
        decide(
            "cancel-file",
            lang.text("取消", "Cancel"),
            ButtonStyle::Quiet,
            false,
        ),
        decide(
            "send-file",
            lang.text("确认发送", "Send"),
            ButtonStyle::Primary,
            true,
        ),
        cx,
    )
}
