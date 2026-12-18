use super::*;
use crate::workspace::device::{Change, DeviceDialog};
use gpui::{Role, rgba};

impl Workspace {
    pub(super) fn device_dialog(&self, dialog: &DeviceDialog, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let decision = &dialog.decision;
        let token = decision.token;
        let (heading, message, label) = match decision.change {
            Change::Forget => (
                lang.text("解除设备配对？", "Unpair this device?"),
                lang.text(
                    "本机将移除配对记录，并中断与这台设备的传输。再次配对前，请在对方设备上也移除配对记录。",
                    "Synra will remove the local pairing and interrupt transfers with this device. Remove the pairing on the other device before pairing again.",
                ),
                lang.text("解除配对", "Unpair"),
            ),
            Change::Unblock => (
                lang.text("解除设备屏蔽？", "Unblock this device?"),
                lang.text(
                    "这台设备将可以重新请求配对。收到新请求时，你仍需核对配对码并确认。",
                    "This device will be able to request pairing again. You will still need to compare the codes and approve a new request.",
                ),
                lang.text("解除屏蔽", "Unblock"),
            ),
        };
        let cancel = ui
            .button(
                format!("device-cancel-{token}"),
                lang.text("取消", "Cancel"),
                ButtonStyle::Selected,
            )
            .track_focus(&dialog.cancel)
            .on_click(cx.listener(move |this, _, w, cx| this.decide_device(token, false, w, cx)));
        let apply = ui
            .button(format!("device-apply-{token}"), label, ButtonStyle::Quiet)
            .track_focus(&dialog.apply)
            .text_color(rgb(ui.danger))
            .on_click(cx.listener(move |this, _, w, cx| this.decide_device(token, true, w, cx)));
        let modal = panel(ui)
            .id(format!("device-change-{token}"))
            .role(Role::AlertDialog)
            .aria_label(heading)
            .aria_description(format!("{} · {}. {message}", decision.name, decision.id))
            .w(px(456.))
            .shadow_lg()
            .p(px(24.))
            .gap(px(16.))
            .child(title(ui, heading))
            .child(
                column()
                    .p(px(12.))
                    .gap(px(4.))
                    .rounded(px(10.))
                    .bg(rgb(ui.raised))
                    .child(
                        ui.text(decision.name.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate(),
                    )
                    .child(ui.caption(decision.id.to_string())),
            )
            .child(ui.text(message))
            .child(row().gap(px(8.)).justify_end().child(cancel).child(apply));
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x09071499))
            .occlude()
            .child(modal)
    }
}
