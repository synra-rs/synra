use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};
use synra_host::{DeviceCard, Pairing, PairingAction, PairingAction::*};
use synra_ui::{ButtonStyle, palette::*};

use super::title;
use crate::workspace::{Workspace, device::Change};

impl Workspace {
    fn operation(
        &self,
        label: &'static str,
        action: PairingAction,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> synra_ui::Button {
        let ui = current(cx);
        let style = if primary {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Quiet
        };
        let mut button = ui
            .button(label, label, style)
            .debug_selector(|| label.into());
        if let Some(dialog) = &self.live.incoming
            && !matches!(action, Start(_))
        {
            let index = match action {
                Accept(_) | Cancel(_) => 0,
                Decline(_) => 1,
                _ => 2,
            };
            button = button.track_focus(&dialog.buttons[index]);
        }
        button.on_click(cx.listener(move |this, _, window, cx| {
            if this.live.confirm.is_some()
                || this.palette.is_some()
                || this.command_pending()
                || matches!(action, Start(id) if !this.devices.is_selected(id))
            {
                return;
            }
            if this.live.incoming.is_none() {
                this.focus_page(window, cx);
            }
            let send = move |host: &synra_host::Host| host.pairing(action);
            if let Start(id) = action {
                this.device_command(id, send, cx);
            } else {
                this.host_command(send, cx);
            }
        }))
    }

    pub(super) fn device_action(
        &self,
        card: &DeviceCard,
        cx: &mut Context<Self>,
    ) -> Option<synra_ui::Button> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let snapshot = self.live.snapshot.as_ref()?;
        let id = card.device_id;
        let group = snapshot.device_group(card);
        if let Some(change) = group.change() {
            let label = match change {
                Change::Unblock => lang.text("解除屏蔽", "Unblock"),
                Change::RemoveHistory => lang.text("移除记录", "Remove from history"),
                Change::Forget => lang.text("解除配对", "Unpair"),
            };
            return Some(
                ui.button(format!("review-device-{id}"), label, ButtonStyle::Quiet)
                    .track_focus(&self.device_action_focus)
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.review_device(id, change, w, cx)),
                    ),
            );
        }
        (group == synra_host::directory::Group::Nearby).then(|| {
            self.operation(lang.text("发起配对", "Pair"), Start(id), true, cx)
                .track_focus(&self.device_action_focus)
        })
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
        let replacing = matches!(pending, Pairing::Incoming(ask) if ask.replacing.is_some());
        let info = div()
            .id(format!("pairing-details-{}", pending.id()))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(10.))
            .overflow_y_scroll()
            .child(ui.caption(if replacing {
                lang.text("对方请求重新配对", "Request to pair again")
            } else if incoming {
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
            .child(ui.text(lang.text(
                "请当面核对两台设备上的六位码。认识对方且数字一致时再确认。",
                "Compare the six digits on both screens. Confirm only if they match and you know the other device.",
            )))
            .child(ui.caption(lang.text(
                "请使用可信网络。文字和插件同步仍为明文。",
                "Use a trusted network. Text and plugin sync use plaintext.",
            )))
            .child(ui.caption(lang.text(
                "配对不会自动授予插件权限。",
                "Pairing does not grant plugin permissions.",
            )))
            .child(div().flex_1());
        let body = detail.child(info);
        if incoming {
            body.child(self.operation(
                if replacing {
                    lang.text("数字一致，替换原配对", "Codes match, replace pairing")
                } else {
                    lang.text("数字一致，确认配对", "Codes match, pair")
                },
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
}
