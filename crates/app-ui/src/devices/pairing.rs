use super::*;
use synra_ui::overlay::{cycle_focus, modal_layer};

impl DevicePage {
    pub(super) fn pair_dialog(
        &self,
        pair: &Pairing,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        use PairingAction::*;
        let ui = current(cx);
        let (name, code, peer, incoming) = match pair {
            Pairing::Incoming(ask) => (&ask.peer_name, ask.code, ask.peer, true),
            Pairing::Outgoing(offer) => (&offer.peer_name, offer.code, offer.peer, false),
        };
        let id = pair.id();
        let replacing = matches!(pair, Pairing::Incoming(ask) if ask.replacing.is_some());
        let title = if replacing {
            "对方请求重新配对"
        } else if incoming {
            "收到配对请求"
        } else {
            "等待对方确认"
        };
        let dismiss = if incoming { Decline(id) } else { Cancel(id) };
        let button = |label: &'static str, action: PairingAction, focus: &FocusHandle, style| {
            ui.button(
                label,
                label,
                if self.state.busy() { Disabled } else { style },
            )
            .h(px(44.))
            .debug_selector(|| label.into())
            .track_focus(focus)
            .on_click(cx.listener(move |this, _, _, cx| this.dispatch(Command::Pair(action), cx)))
        };
        let info = column()
            .id("pair-summary")
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(6.))
            .child(ui.section_heading(title))
            .child(ui.text(name.clone()).truncate())
            .child(ui.caption(peer.to_string()).text_size(px(12.)))
            .child(
                ui.text(code.as_text())
                    .text_center()
                    .text_size(px(34.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ui.lilac)),
            )
            .child(ui.text("请当面核对两台设备上的六位码。认识对方且数字一致时再确认。"))
            .child(ui.caption("请使用可信网络。文字和插件同步仍为明文。配对不会授予插件权限。"));
        let mut modal = ui
            .panel()
            .id(format!("pair-{id}"))
            .role(Role::AlertDialog)
            .aria_label(title)
            .w(px((width - 32.).clamp(240., 436.)))
            .max_h(px(height - 16.))
            .p(px(16.))
            .gap(px(10.))
            .shadow_lg()
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, w, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => this.dispatch(Command::Pair(dismiss), cx),
                    "tab" => {
                        let order = [&this.cancel, &this.apply, &this.block];
                        cycle_focus(
                            &order[..if incoming { 3 } else { 1 }],
                            ev.keystroke.modifiers.shift,
                            w,
                            cx,
                        )
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(info);
        if incoming {
            modal = modal
                .child(button(
                    if replacing {
                        "数字一致，替换原配对"
                    } else {
                        "数字一致，确认配对"
                    },
                    Accept(id),
                    &self.apply,
                    Primary,
                ))
                .child(
                    row()
                        .justify_between()
                        .child(button("拒绝并屏蔽", Block(id), &self.block, Quiet))
                        .child(button("拒绝", dismiss, &self.cancel, Selected)),
                );
        } else {
            modal = modal.child(button("撤回配对", dismiss, &self.cancel, Selected));
        }
        modal_layer(modal)
    }
}
