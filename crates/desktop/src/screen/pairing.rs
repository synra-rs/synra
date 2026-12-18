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
        let ui = current(cx);
        let snapshot = self.live.snapshot.as_ref()?;
        let id = card.device_id;
        let (label, action) = if card.blocked {
            ("解除屏蔽", Unblock(id))
        } else if card.paired {
            ("解除配对", Forget(id))
        } else if snapshot.nearby.contains(&id) {
            return Some(self.operation("发起配对", Start(id), true, cx));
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
        let ui = current(cx);
        let (name, code, id, incoming) = match pending {
            Pairing::Outgoing(offer) => (&offer.peer_name, offer.code, offer.peer, false),
            Pairing::Incoming(ask) => (&ask.peer_name, ask.code, ask.peer, true),
        };
        let body = detail
            .child(ui.caption(if incoming {
                "收到配对请求"
            } else {
                "等待对方确认"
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
            .child(ui.text("请核对两台设备上的六位数字。只有数字一致且你认识对方时才确认。"))
            .child(ui.caption("配对不会自动授予插件权限。"))
            .child(div().flex_1());
        if incoming {
            body.child(self.operation("数字一致，确认配对", Accept(pending.id()), true, cx))
                .child(self.operation("拒绝", Decline(pending.id()), false, cx))
                .child(self.operation("拒绝并屏蔽", Block(pending.id()), false, cx))
        } else {
            body.child(self.operation("撤回配对", Cancel(pending.id()), false, cx))
        }
    }

    pub(super) fn confirm_change(
        &self,
        detail: Div,
        action: PairingAction,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let (id, title_text, message) = match action {
            Forget(id) => (
                id,
                "解除配对",
                "本机将移除配对记录。再次配对前，对方也需要移除记录。",
            ),
            Unblock(id) => (id, "解除屏蔽", "对方将可以重新请求配对，需要你再次确认。"),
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
            .child(self.operation("确认", action, true, cx))
            .child(
                ui.button("dismiss", "取消", ButtonStyle::Quiet)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.live.confirm = None;
                        cx.notify();
                    })),
            )
    }
}
