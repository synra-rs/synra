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
        let mut controls = row().gap(px(8.)).child(badge);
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
        let mut body = column().flex_none().gap(px(9.)).child(
            ui.text(lang.text("能力授权", "Permissions"))
                .font_weight(FontWeight::SEMIBOLD),
        );
        if card.capabilities.is_empty() {
            body = body.child(ui.caption(lang.text(
                "未请求额外能力，仍需单独允许运行。",
                "No additional access requested. You must still allow this plugin to run.",
            )));
        }
        if draft.is_some() {
            body = body.child(ui.caption(lang.text(
                "逐项选择要授予的能力。未授权的必需能力会阻止插件启动。",
                "Choose permissions individually. Missing required permissions prevent startup.",
            )));
        }
        for cap in &card.capabilities {
            let mut line = row().gap(px(12.)).child(ability(lang, ui, cap).flex_1());
            if cap.kind == synra_host::CapabilityKind::Unavailable {
                line = line.child(ui.status(lang.text("暂不支持", "Unavailable"), Tone::Warning));
            } else if let Some((_, allowed)) = draft {
                let name = cap.name.clone();
                let granted = allowed.contains(&name);
                let label = if granted {
                    lang.text("已选中", "Selected")
                } else {
                    lang.text("未授权", "Denied")
                };
                let toggle = ui
                    .button(format!("grant-{name}"), label, option(granted))
                    .aria_label(format!("{label} · {name}"))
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
            } else {
                line = line.child(if cap.granted {
                    ui.status(lang.text("已授权", "Granted"), Tone::Good)
                } else {
                    ui.status(lang.text("未授权", "Denied"), Tone::Neutral)
                });
            }
            body = body.child(line);
        }
        body
    }
}
