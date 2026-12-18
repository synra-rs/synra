use super::*;
use synra_host::KeyDecision;

impl Workspace {
    pub(super) fn decisions(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let key = card.key.clone();
        let actions = row().gap(px(8.)).justify_end();
        if let Some((target, allowed)) = &self.plugins.draft
            && target == &key
        {
            let grants = allowed.iter().cloned().collect();
            return column()
                .gap(px(8.))
                .child(ui.caption(lang.text(
                    "保存后允许此版本运行。插件保持停用，直至你选择启用。",
                    "Allow this version to run. It will stay disabled until you enable it.",
                )))
                .child(actions.child(cancel(cx)).child(command(
                    "permit",
                    lang.text("保存并允许运行", "Save and allow"),
                    ButtonStyle::Primary,
                    Act::Consent(key, grants),
                    cx,
                )));
        }
        if let Some(action) = self.plugins.confirm.as_ref() {
            let prompt = match action {
                Act::Enable(target) if target == &key && card.approved && !card.enabled => Some((
                    lang.text(
                        "启用后，插件可以使用已授予的权限，并在下次启动时自动运行。",
                        "The plugin can use its granted permissions and run at the next startup.",
                    ),
                    lang.text("确认启用", "Enable plugin"),
                )),
                Act::Disable(target) if target == &key && card.enabled => Some((
                    lang.text(
                        "将关闭插件窗口并停止正在进行的控制。保留权限和本地数据。",
                        "This closes plugin windows and stops remote control. Permissions and local data are kept.",
                    ),
                    lang.text("确认停用", "Disable plugin"),
                )),
                Act::Remove(target) if target == &key => Some((
                    lang.text(
                        "将永久删除插件文件、授权和本地插件数据。宿主审计记录按保留期清理。",
                        "Permanently removes this plugin, its permissions and its data. Host audit entries follow the retention setting.",
                    ),
                    lang.text("确认卸载", "Uninstall"),
                )),
                Act::Revoke(target) if target == &key => Some((
                    lang.text(
                        "将停止插件并撤销运行许可和已授予的能力。",
                        "This stops the plugin and revokes all permissions, including permission to run.",
                    ),
                    lang.text("确认撤权", "Revoke"),
                )),
                Act::Reload(target) if target == &key => Some((
                    lang.text(
                        "将关闭此插件的窗口并重新校验已安装的版本。保留授权和本地数据，未保存的内容会丢失。",
                        "This closes the plugin window and verifies the installed version again. Permissions and stored data stay intact. Unsaved changes will be lost.",
                    ),
                    lang.text("确认重载", "Reload"),
                )),
                Act::Publisher(request, signer, choice)
                    if self.live.snapshot.as_ref().is_some_and(|s| s.plugins.publisher_request == *request)
                       && card.signer.as_ref() == Some(signer) =>
                {
                    Some((
                        publisher_message(lang, *choice),
                        lang.text("确认变更", "Apply change"),
                    ))
                }
                _ => None,
            };
            if let Some((message, label)) = prompt {
                return column()
                    .gap(px(8.))
                    .child(ui.text(message).text_color(rgb(ui.warn)))
                    .child(actions.child(cancel(cx)).child(apply_change(
                        label,
                        action.clone(),
                        cx,
                    )));
            }
        }
        let key_revoked = card.signer.as_ref().is_some_and(|key| {
            self.live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.fingerprint_revoked(&key.fingerprint))
        });
        if card.enabled {
            actions
                .child(confirm(
                    lang.text("撤销权限", "Revoke access"),
                    Act::Revoke(key.clone()),
                    cx,
                ))
                .child(request_change(
                    "disable",
                    lang.text("停用", "Disable"),
                    ButtonStyle::Selected,
                    Act::Disable(key.clone()),
                    cx,
                ))
                .when(
                    card.approved && !key_revoked && !self.live.recovery.plugins_paused(),
                    |el| el.child(confirm(lang.text("重载", "Reload"), Act::Reload(key), cx)),
                )
        } else if key_revoked || self.live.recovery.plugins_paused() {
            actions
                .child(confirm(
                    lang.text("卸载", "Uninstall"),
                    Act::Remove(key.clone()),
                    cx,
                ))
                .when(card.approved, |el| {
                    el.child(confirm(
                        lang.text("撤销权限", "Revoke access"),
                        Act::Revoke(key),
                        cx,
                    ))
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
                .child(confirm(
                    lang.text("卸载", "Uninstall"),
                    Act::Remove(key.clone()),
                    cx,
                ))
                .when(card.approved, |el| {
                    el.child(confirm(
                        lang.text("撤销权限", "Revoke access"),
                        Act::Revoke(key.clone()),
                        cx,
                    ))
                })
                .child(
                    ui.button(
                        "edit-grants",
                        if card.approved {
                            lang.text("调整授权", "Edit access")
                        } else {
                            lang.text("审核权限", "Review access")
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
                    el.child(request_change(
                        "enable",
                        lang.text("启用", "Enable"),
                        ButtonStyle::Primary,
                        Act::Enable(key),
                        cx,
                    ))
                })
        }
    }
}

pub(in crate::screen) fn cancel(cx: &mut Context<Workspace>) -> Stateful<Div> {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    ui.button(
        "cancel-edit",
        lang.text("取消", "Cancel"),
        ButtonStyle::Quiet,
    )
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
    request_change(label, label, ButtonStyle::Quiet, action, cx)
}

fn request_change(
    id: &'static str,
    label: &'static str,
    style: ButtonStyle,
    action: Act,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ui = current(cx);
    ui.button(id, label, style)
        .on_click(cx.listener(move |this, _, w, cx| {
            this.focus_page(w, cx);
            this.plugins.error = None;
            this.plugins.notice = None;
            this.plugins.confirm = Some(action.clone());
            cx.notify();
        }))
}

fn apply_change(label: &'static str, action: Act, cx: &mut Context<Workspace>) -> Stateful<Div> {
    current(cx)
        .button("confirm-change", label, ButtonStyle::Selected)
        .on_click(cx.listener(move |this, _, w, cx| {
            // An old button cannot approve another decision after cancellation,
            // navigation or a catalog refresh invalidating the selected revision.
            if this.plugins.confirm.as_ref() == Some(&action) {
                this.focus_page(w, cx);
                this.plugin_command(action.clone(), cx);
            }
        }))
}

pub(in crate::screen) fn publisher_message(
    lang: synra_host::Language,
    choice: KeyDecision,
) -> &'static str {
    match choice {
        KeyDecision::Trusted => lang.text(
            "请先核对指纹。信任该密钥不会授予插件权限。",
            "Verify the fingerprint first. Trusting a key grants no plugin permissions.",
        ),
        KeyDecision::Revoked => lang.text(
            "使用此密钥签名的所有插件都将停止，后续启动及安装会被拒绝。",
            "All plugins signed by this key will stop. Future launches and installs will be blocked.",
        ),
        KeyDecision::Seen => lang.text(
            "清除此发布者的信任或吊销决定。已停用的插件仍需手动启用。",
            "Clear this publisher’s trust or revocation decision. Disabled plugins stay disabled.",
        ),
    }
}
