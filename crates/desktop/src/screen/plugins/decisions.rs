use super::*;
use synra_host::KeyDecision;

impl Workspace {
    pub(super) fn decisions(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let key = card.key.clone();
        let actions = row().gap(px(8.)).justify_end();
        if let Some((target, allowed)) = &self.plugins.draft
            && target == &key
        {
            let grants = allowed.iter().cloned().collect();
            return column()
                .gap(px(8.))
                .child(ui.caption("保存后允许此版本运行。插件保持停用，直至你选择启用。"))
                .child(actions.child(cancel(cx)).child(command(
                    "permit",
                    "保存并允许运行",
                    ButtonStyle::Primary,
                    Act::Consent(key, grants),
                    cx,
                )));
        }
        if let Some(action) = self.plugins.confirm.as_ref() {
            let message = match action {
                Act::Remove(target) if target == &key => {
                    Some("将删除插件文件、授权和本地插件数据，无法撤销。")
                }
                Act::Revoke(target) if target == &key => {
                    Some("将停止插件并撤销运行许可和已授予的能力。")
                }
                Act::Publisher(target, signer, choice)
                    if target == &key && card.signer.as_ref() == Some(signer) =>
                {
                    Some(match choice {
                        KeyDecision::Trusted => "请先核对指纹。信任该密钥不会授予插件权限。",
                        KeyDecision::Revoked => {
                            "使用此密钥签名的所有插件都将停止，后续启动及安装会被拒绝。"
                        }
                        KeyDecision::Seen => "将恢复为未设置信任，解除该密钥的信任或吊销决定。",
                    })
                }
                _ => None,
            };
            if let Some(message) = message {
                return column()
                    .gap(px(8.))
                    .child(ui.text(message).text_color(rgb(ui.warn)))
                    .child(actions.child(cancel(cx)).child(command(
                        "confirm-change",
                        if matches!(action, Act::Remove(_)) {
                            "确认卸载"
                        } else if matches!(action, Act::Publisher(..)) {
                            "确认变更"
                        } else {
                            "确认撤权"
                        },
                        ButtonStyle::Selected,
                        action.clone(),
                        cx,
                    )));
            }
        }
        if card
            .signer
            .as_ref()
            .is_some_and(|key| key.decision == KeyDecision::Revoked)
            && !card.enabled
        {
            return actions.child(confirm("卸载", Act::Remove(key), cx));
        }
        if card.enabled {
            actions
                .child(confirm("撤销权限", Act::Revoke(key.clone()), cx))
                .child(command(
                    "disable",
                    "停用",
                    ButtonStyle::Selected,
                    Act::Disable(key),
                    cx,
                ))
        } else if self.live.recovery.plugins_paused() {
            actions
                .child(confirm("卸载", Act::Remove(key.clone()), cx))
                .when(card.approved, |el| {
                    el.child(confirm("撤销权限", Act::Revoke(key), cx))
                })
        } else {
            let grants = card
                .capabilities
                .iter()
                .filter(|cap| cap.granted)
                .map(|cap| cap.name.clone())
                .collect::<std::collections::BTreeSet<_>>();
            let target = key.clone();
            actions
                .child(confirm("卸载", Act::Remove(key.clone()), cx))
                .when(card.approved, |el| {
                    el.child(confirm("撤销权限", Act::Revoke(key.clone()), cx))
                })
                .child(
                    ui.button(
                        "edit-grants",
                        if card.approved {
                            "调整授权"
                        } else {
                            "审核权限"
                        },
                        if card.approved {
                            ButtonStyle::Selected
                        } else {
                            ButtonStyle::Primary
                        },
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_page(window, cx);
                        this.plugins.draft = Some((target.clone(), grants.clone()));
                        this.plugins.error = None;
                        cx.notify();
                    })),
                )
                .when(card.approved, |el| {
                    el.child(command(
                        "enable",
                        "启用",
                        ButtonStyle::Primary,
                        Act::Enable(key),
                        cx,
                    ))
                })
        }
    }
}

fn cancel(cx: &mut Context<Workspace>) -> Stateful<Div> {
    let ui = current(cx);
    ui.button("cancel-edit", "取消", ButtonStyle::Quiet)
        .on_click(cx.listener(|this, _, w, cx| {
            this.focus_page(w, cx);
            this.plugins.clear_draft();
            cx.notify();
        }))
}

pub(super) fn confirm(
    label: &'static str,
    action: Act,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ui = current(cx);
    ui.button(label, label, ButtonStyle::Quiet)
        .on_click(cx.listener(move |this, _, w, cx| {
            this.focus_page(w, cx);
            this.plugins.confirm = Some(action.clone());
            cx.notify();
        }))
}
