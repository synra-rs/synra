use super::*;
use crate::workspace::device::{Change, DeviceDialog, Target};
use gpui::Role;

impl Workspace {
    pub(super) fn device_dialog(&self, dialog: &DeviceDialog, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let decision = &dialog.decision;
        let token = decision.token;
        let (heading, message, label) = match decision.change() {
            None => (
                lang.text("清空所有曾见记录？", "Clear all device history?"),
                lang.text(
                    "将清空本机的所有曾见记录，包括未显示在当前列表中的记录。已配对、附近和已屏蔽的设备不受影响。",
                    "This clears all local history, including hidden results. Paired, nearby and blocked devices are kept.",
                ),
                lang.text("确认清空", "Clear history"),
            ),
            Some(Change::RemoveHistory) => (
                lang.text("移除曾见记录？", "Remove from history?"),
                lang.text(
                    "仅移除本机上的这条发现记录。再次发现该设备时，它会重新出现在附近。",
                    "Only this local record will be removed. The device can appear nearby again if rediscovered.",
                ),
                lang.text("移除记录", "Remove"),
            ),
            Some(Change::Forget) => (
                lang.text("解除设备配对？", "Unpair this device?"),
                lang.text(
                    "这会中断相关传输，并通知对方解除配对。若对方离线，将在重新发现后重试。",
                    "Synra will stop transfers and notify the other device to unpair. If it’s offline, Synra will retry when it’s discovered again.",
                ),
                lang.text("解除配对", "Unpair"),
            ),
            Some(Change::Unblock) => (
                lang.text("解除设备屏蔽？", "Unblock this device?"),
                lang.text(
                    "这台设备将可以重新请求配对。收到新请求时，你仍需核对配对码并确认。",
                    "This device will be able to request pairing again. You will still need to compare the codes and approve a new request.",
                ),
                lang.text("解除屏蔽", "Unblock"),
            ),
        };
        let (name, detail) = match &decision.target {
            Target::Device { id, name, .. } => (name.clone(), Some(id.to_string())),
            Target::History(history) => {
                let count = history.count();
                (
                    crate::localized!(lang, "共 {count} 条曾见记录", "History entries: {count}"),
                    None,
                )
            }
        };
        let description = match &detail {
            Some(id) => format!("{name} · {id}. {message}"),
            None => format!("{name}. {message}"),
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
            .aria_description(description)
            .w(self.layout.modal_width(456.))
            .max_h(px((self.layout.height - 24.).max(80.)))
            .overflow_y_scroll()
            .shadow_lg()
            .p(px(if self.layout.compact {
                14.
            } else {
                synra_ui::metrics::DIALOG_PADDING
            }))
            .gap(px(16.))
            .child(title(ui, heading))
            .child(
                column()
                    .p(px(12.))
                    .gap(px(4.))
                    .rounded(px(10.))
                    .bg(rgb(ui.raised))
                    .child(ui.text(name).font_weight(FontWeight::SEMIBOLD).truncate())
                    .when_some(detail, |card, id| card.child(ui.caption(id))),
            )
            .child(ui.text(message))
            .child(
                row()
                    .gap(px(synra_ui::metrics::ACTION_GAP))
                    .justify_end()
                    .child(cancel)
                    .child(apply),
            );
        modal_layer(modal)
    }
}
