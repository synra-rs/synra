use super::decisions::confirm;
use super::*;
use synra_host::{KeyDecision, SigningKey};

impl Workspace {
    pub(super) fn signer_controls(
        &self,
        card: &PluginCard,
        signer: &SigningKey,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        use KeyDecision::*;
        let badge = match signer.decision {
            Seen => ui.status("未设置信任", Tone::Neutral),
            Trusted => ui.status("已信任密钥", Tone::Good),
            Revoked => ui.status("已吊销密钥", Tone::Warning),
        };
        let controls = row().gap(px(8.)).child(badge);
        if self.plugins.busy() || self.plugins.confirm.is_some() || self.plugins.draft.is_some() {
            return controls;
        }
        let change = |decision| Act::Publisher(card.key.clone(), signer.clone(), decision);
        controls
            .child(div().flex_1())
            .when(signer.decision != Revoked, |el| {
                el.child(confirm("吊销密钥", change(Revoked), cx))
            })
            .child(if signer.decision == Seen {
                confirm("信任密钥", change(Trusted), cx)
            } else {
                confirm("重置信任", change(Seen), cx)
            })
    }

    pub(super) fn capabilities(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let draft = self
            .plugins
            .draft
            .as_ref()
            .filter(|(key, _)| *key == card.key);
        let mut body = column()
            .flex_none()
            .gap(px(9.))
            .child(ui.text("能力授权").font_weight(FontWeight::SEMIBOLD));
        if card.capabilities.is_empty() {
            body = body.child(ui.caption("未请求额外能力，仍需单独允许运行。"));
        }
        if draft.is_some() {
            body = body.child(ui.caption("逐项选择要授予的能力。未授权的必需能力会阻止插件启动。"));
        }
        for cap in &card.capabilities {
            let mut line = row().gap(px(12.)).child(ability(ui, cap).flex_1());
            if cap.kind == synra_host::CapabilityKind::Unavailable {
                line = line.child(ui.status("暂不支持", Tone::Warning));
            } else if let Some((_, allowed)) = draft {
                let name = cap.name.clone();
                let granted = allowed.contains(&name);
                let label = if granted { "已选中" } else { "未授权" };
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
                line = line.child(toggle);
            } else {
                line = line.child(if cap.granted {
                    ui.status("已授权", Tone::Good)
                } else {
                    ui.status("未授权", Tone::Neutral)
                });
            }
            body = body.child(line);
        }
        body
    }
}
