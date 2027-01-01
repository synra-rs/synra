//! Host-owned confirmation. Only the details scroll, keeping the transport
//! warning and the explicit decision visible even in a short window.
#[cfg(all(test, debug_assertions, feature = "smoke"))]
mod tests;

use super::*;
use gpui::{App, ScrollHandle};
use synra_host::DeviceId;

pub(super) struct Outgoing<'a> {
    pub heading: &'static str,
    pub peer: DeviceId,
    pub name: &'a str,
    pub details: Div,
    pub online: bool,
    pub encrypted: bool,
}

impl Outgoing<'_> {
    pub fn render(
        self,
        scroll: &ScrollHandle,
        cancel: synra_ui::Button,
        send: synra_ui::Button,
        cx: &App,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let warning = if self.online && self.encrypted {
            lang.text("文件将通过配对验证的加密连接发送。请核对设备和接收插件。",
                "Files use an encrypted connection verified during pairing. Check the recipient and plugin.")
        } else if self.online {
            lang.text(
                "连接未加密。请核对接收设备，仅在可信网络发送非敏感内容。",
                "Unencrypted connection. Verify the recipient and send only non-sensitive content on a trusted network.",
            )
        } else {
            lang.text(
                "暂时无法确认接收设备，请检查配对和连接。",
                "Destination unavailable. Check pairing and connectivity.",
            )
        };
        column()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap(px(14.))
            .child(title(ui, self.heading).flex_none())
            .child(
                column()
                    .id("outgoing-details")
                    .track_scroll(scroll)
                    .overflow_y_scroll()
                    .min_h_0()
                    .gap(px(14.))
                    .bg(rgb(ui.screen))
                    .rounded(px(12.))
                    .p(px(16.))
                    .child(
                        column()
                            .flex_none()
                            .gap(px(4.))
                            .child(ui.caption(lang.text("接收设备", "Destination device")))
                            .child(ui.text(self.name.to_owned()).whitespace_normal())
                            .child(ui.caption(self.peer.to_string())),
                    )
                    .child(self.details.flex_none()),
            )
            .child(
                ui.caption(warning)
                    .debug_selector(|| "outgoing-warning".into())
                    .text_color(rgb(ui.warn))
                    .bg(rgb(ui.warn_surface))
                    .rounded(px(8.))
                    .p(px(10.))
                    .flex_none(),
            )
            .child(
                row()
                    .debug_selector(|| "outgoing-actions".into())
                    .flex_none()
                    .gap(px(10.))
                    .justify_end()
                    .child(cancel)
                    .when(self.online, |el| el.child(send)),
            )
    }
}
