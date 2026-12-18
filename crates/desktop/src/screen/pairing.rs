use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb};
use synra_host::{DeviceCard, Pairing, PairingAction, PairingAction::*};
use synra_ui::{ButtonStyle, palette::*};

use super::title;
use crate::workspace::Workspace;

impl Workspace {
    fn operation(
        &self,
        label: &'static str,
        action: PairingAction,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = current(cx);
        let style = if primary {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Quiet
        };
        ui.button(label, label, style)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus_page(window, cx);
                this.host_command(move |host| host.pairing(action), cx);
            }))
    }

    pub(super) fn device_action(
        &self,
        card: &DeviceCard,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let snapshot = self.live.snapshot.as_ref()?;
        let id = card.device_id;
        let (label, action) = if card.blocked {
            (lang.text("解除屏蔽", "Unblock"), Unblock(id))
        } else if card.paired {
            (lang.text("解除配对", "Unpair"), Forget(id))
        } else if snapshot.nearby.contains(&id) {
            return Some(self.operation(lang.text("发起配对", "Pair"), Start(id), true, cx));
        } else {
            return None;
        };
        Some(
            ui.button(label, label, ButtonStyle::Quiet)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.devices.is_selected(id) {
                        this.live.confirm = Some(action);
                        cx.notify();
                    }
                })),
        )
    }

    pub(super) fn pairing_prompt(
        &self,
        detail: Div,
        pending: &Pairing,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let (name, code, id, incoming) = match pending {
            Pairing::Outgoing(offer) => (&offer.peer_name, offer.code, offer.peer, false),
            Pairing::Incoming(ask) => (&ask.peer_name, ask.code, ask.peer, true),
        };
        let body = detail
            .child(ui.caption(if incoming {
                lang.text("收到配对请求", "Pairing request")
            } else {
                lang.text("等待对方确认", "Waiting for confirmation")
            }))
            .child(title(ui, name.clone()).truncate())
            .child(ui.caption(id.to_string()).truncate())
            .child(div().flex_1())
            .child(
                ui.text(code.as_text())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(38.))
                    .text_center()
                    .text_color(rgb(ui.lilac)),
            )
            .child(ui.text(lang.text("请核对两台设备上的六位数字。只有数字一致且你认识对方时才确认。", "Compare all six digits on both devices. Confirm only if they match and you recognize the other device.")))
            .child(ui.caption(lang.text("配对不会自动授予插件权限。", "Pairing does not grant plugin permissions.")))
            .child(div().flex_1());
        if incoming {
            body.child(self.operation(
                lang.text("数字一致，确认配对", "Codes match, pair"),
                Accept(pending.id()),
                true,
                cx,
            ))
            .child(self.operation(
                lang.text("拒绝", "Decline"),
                Decline(pending.id()),
                false,
                cx,
            ))
            .child(self.operation(
                lang.text("拒绝并屏蔽", "Decline and block"),
                Block(pending.id()),
                false,
                cx,
            ))
        } else {
            body.child(self.operation(
                lang.text("撤回配对", "Cancel request"),
                Cancel(pending.id()),
                false,
                cx,
            ))
        }
    }

    pub(super) fn confirm_change(
        &self,
        detail: Div,
        action: PairingAction,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let (id, title_text, message) = match action {
            Forget(id) => (
                id,
                lang.text("解除配对", "Unpair"),
                lang.text("本机将移除配对记录。再次配对前，对方也需要移除记录。", "This removes the local pairing. Remove it on the other device before pairing again."),
            ),
            Unblock(id) => (id, lang.text("解除屏蔽", "Unblock"), lang.text("对方将可以重新请求配对，需要你再次确认。", "This device can request pairing again. You will still need to approve it.")),
            _ => return detail,
        };
        let name = self
            .live
            .snapshot
            .as_ref()
            .and_then(|s| s.devices.iter().find(|d| d.device_id == id))
            .map(|row| row.display_name.clone())
            .unwrap_or_default();
        detail
            .child(title(ui, title_text))
            .child(ui.text(name).truncate())
            .child(ui.caption(id.to_string()).truncate())
            .child(ui.text(message))
            .child(div().flex_1())
            .child(self.operation(lang.text("确认", "Confirm"), action, true, cx))
            .child(
                ui.button("dismiss", lang.text("取消", "Cancel"), ButtonStyle::Quiet)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.live.confirm = None;
                        cx.notify();
                    })),
            )
    }
}
