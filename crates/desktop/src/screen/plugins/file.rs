//! Only host-owned information appears here. No guest subtree stays interactive.
use super::*;
use synra_host::FileChoice;

pub(super) fn confirmation(
    card: &PluginCard,
    file: &FileChoice,
    cx: &mut Context<Workspace>,
) -> Div {
    let ui = current(cx);
    let decide = |id: &'static str, label: &'static str, style, send| {
        ui.button(id, label, style)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus_page(window, cx);
                this.resolve_file(send, cx);
            }))
    };
    column()
        .flex_1()
        .min_h_0()
        .gap(px(16.))
        .child(title(ui, "确认发送文件"))
        .child(ui.caption(format!("请求插件 · {}", card.key.id)).truncate())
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
                        .child(ui.caption("接收设备"))
                        .child(ui.text(file.device_name().to_owned()).truncate())
                        .child(ui.caption(file.peer().to_string())),
                )
                .child(
                    column()
                        .gap(px(6.))
                        .child(ui.caption("所选文件"))
                        .child(ui.text(file.file_name().to_owned()))
                        .child(ui.caption(super::super::transfer::bytes(file.size()))),
                ),
        )
        .child(ui.caption("仅允许本次发送。对方确认接收后才会传输文件内容。"))
        .child(
            row()
                .gap(px(10.))
                .child(decide("cancel-file", "取消", ButtonStyle::Quiet, false))
                .child(decide("send-file", "确认发送", ButtonStyle::Primary, true)),
        )
}
