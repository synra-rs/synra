//! Only host-owned information appears here. No guest subtree stays interactive.
use super::*;
use synra_host::FileChoice;

pub(super) fn confirmation(
    card: &PluginCard,
    request: synra_host::RequestId,
    file: &FileChoice,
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
    column()
        .flex_1()
        .min_h_0()
        .gap(px(16.))
        .child(title(
            ui,
            lang.text("确认发送文件", "Confirm file transfer"),
        ))
        .child(
            ui.caption(crate::localized!(
                lang,
                "请求插件 · {}",
                "Requested by · {}",
                card.key.id
            ))
            .truncate(),
        )
        .child(
            column()
                .id("file-details")
                .overflow_y_scroll()
                .min_h_0()
                .gap(px(16.))
                .bg(rgb(ui.screen))
                .rounded(px(12.))
                .p(px(20.))
                .child(
                    column()
                        .gap(px(6.))
                        .child(ui.caption(lang.text("接收设备", "Destination device")))
                        .child(ui.text(file.device_name().to_owned()).truncate())
                        .child(ui.caption(file.peer().to_string())),
                )
                .child(
                    column()
                        .gap(px(6.))
                        .child(ui.caption(lang.text("所选文件", "Selected file")))
                        .child(ui.text(file.file_name().to_owned()))
                        .child(ui.caption(super::super::transfer::bytes(file.size()))),
                ),
        )
        .child(ui.caption(lang.text(
            "仅允许本次发送。对方确认接收后才会传输文件内容。",
            "Approve this transfer only. File data is sent after the other device accepts.",
        )))
        .when(!online, |el| {
            el.child(ui.caption(lang.text(
                "暂时无法确认接收设备，请检查配对和连接。",
                "Destination unavailable. Check pairing and connectivity.",
            )))
        })
        .child(
            row()
                .gap(px(10.))
                .child(decide(
                    "cancel-file",
                    lang.text("取消", "Cancel"),
                    ButtonStyle::Quiet,
                    false,
                ))
                .when(online, |el| {
                    el.child(decide(
                        "send-file",
                        lang.text("确认发送", "Send"),
                        ButtonStyle::Primary,
                        true,
                    ))
                }),
        )
}
