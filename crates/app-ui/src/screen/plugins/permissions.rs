use super::decisions::confirm;
use super::*;
use synra_host::{KeyDecision, SigningKey};

impl Workspace {
    pub(in crate::screen) fn signer_controls(
        &self,
        signer: &SigningKey,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        use KeyDecision::*;
        let badge = match signer.decision {
            Seen => ui.status(lang.text("未设置信任", "Undecided"), Tone::Neutral),
            Trusted => ui.status(lang.text("已信任密钥", "Trusted key"), Tone::Good),
            Revoked => ui.status(lang.text("已吊销密钥", "Revoked key"), Tone::Warning),
        };
        let mut controls = row().flex_wrap().gap(px(8.)).child(badge);
        let Some(snapshot) = &self.live.snapshot else {
            return controls;
        };
        let library = &snapshot.plugins;
        let blocked =
            signer.decision != Revoked && library.fingerprint_revoked(&signer.fingerprint);
        if blocked {
            controls = controls.child(ui.status(
                lang.text("同指纹已吊销", "Fingerprint revoked"),
                Tone::Warning,
            ));
        }
        if !library.publishers.contains(signer) {
            return controls.child(ui.status(
                lang.text(
                    "指纹未记录，无法更改信任",
                    "Fingerprint not recorded. Trust unavailable.",
                ),
                Tone::Warning,
            ));
        }
        if self.live.recovery.plugins_paused()
            || self.plugins.busy()
            || self.plugins.confirm.is_some()
            || self.plugins.draft.is_some()
        {
            return controls;
        }
        let change = |decision| Act::Publisher(library.publisher_request, signer.clone(), decision);
        controls
            .child(div().flex_1())
            .when(signer.decision != Revoked, |el| {
                el.child(confirm(
                    lang.text("吊销密钥", "Revoke key"),
                    change(Revoked),
                    cx,
                ))
            })
            .when(!blocked || signer.decision != Seen, |el| {
                el.child(if signer.decision == Seen {
                    confirm(lang.text("信任密钥", "Trust key"), change(Trusted), cx)
                } else {
                    confirm(lang.text("重置信任", "Reset trust"), change(Seen), cx)
                })
            })
    }

    pub(super) fn capabilities(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let draft = self
            .plugins
            .draft
            .as_ref()
            .filter(|(key, _)| *key == card.key);
        let mut body = column().flex_none().gap(px(9.));
        if card.capabilities.is_empty() {
            body = body.child(ui.note(
                "none-requested",
                lang.text("未请求额外能力。", "No additional access requested."),
            ));
        }
        if draft.is_some() {
            body = body.child(ui.note("permission-risk", lang.text(
                "可调整可选权限。未授权的必需能力会阻止插件启动。",
                "Choose permissions individually. Missing required permissions prevent startup.",
            )));
        }
        for cap in &card.capabilities {
            let mut line = row()
                .flex_none()
                .gap(px(12.))
                .child(ability(lang, ui, cap).flex_1().min_w_0());
            if cap.kind != synra_host::CapabilityKind::Unavailable
                && let Some((_, allowed)) = draft
            {
                let name = cap.name.clone();
                let granted = allowed.contains(&name);
                let label = if granted {
                    lang.text("已选中", "Selected")
                } else {
                    lang.text("未授权", "Denied")
                };
                let toggle = ui
                    .button(format!("grant-{name}"), label, option(granted))
                    .aria_label(format!("{} · {label} · {name}", cap.description(lang)))
                    .aria_selected(granted)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some((_, draft)) = &mut this.plugins.draft else {
                            return;
                        };
                        if !draft.remove(&name) {
                            draft.insert(name.clone());
                        }
                        cx.notify();
                    }));
                body = body.child(focus_row(
                    &self.plugins.scroll,
                    format!("permission-{}", cap.name),
                    line.child(toggle),
                ));
                continue;
            }
            let (state, tone) = if cap.kind == synra_host::CapabilityKind::Unavailable {
                (lang.text("暂不支持", "Unavailable"), Tone::Warning)
            } else if cap.granted {
                (lang.text("已授权", "Granted"), Tone::Good)
            } else {
                (lang.text("未授权", "Denied"), Tone::Neutral)
            };
            line = line.child(
                ui.status(state, tone)
                    .id(format!("access-{}", cap.name))
                    .role(gpui::Role::Label)
                    .aria_label(format!("{} · {state}", cap.description(lang))),
            );
            body = body.child(line);
        }
        body
    }
}
