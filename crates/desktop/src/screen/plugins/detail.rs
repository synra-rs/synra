use super::*;

fn path(ui: &Palette, value: &str) -> Div {
    ui.caption(value.replace('\\', "\\\u{200b}").replace('/', "/\u{200b}"))
}

fn signature(ui: &Palette, publisher: &str, key: Option<&str>) -> Div {
    let mut block = column()
        .flex_none()
        .gap(px(6.))
        .child(ui.caption(format!("声明的发布者 · {publisher}")));
    if let Some(key) = key {
        block = block
            .child(ui.text(format!("签名指纹 · {key}")))
            .child(ui.caption("签名已经校验。请与发布者核对指纹。"));
    } else {
        block = block.child(ui.status("未签名 · 无法确认发布者身份", Tone::Warning));
    }
    block
}

fn heading(ui: &Palette, name: &str, id: &str, version: &str) -> Div {
    column()
        .min_w_0()
        .gap(px(4.))
        .child(title(ui, name.to_owned()).truncate())
        .child(ui.caption(format!("{id}  ·  v{version}  ·  Wasm 组件")))
}

fn section(id: String) -> Stateful<Div> {
    column()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(14.))
}

impl Workspace {
    pub(super) fn package_review(&self, review: &PackageReview, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let updating = review.previous.is_some();
        let subtitle = match &review.previous {
            Some(version) => format!("升级审核 · 当前版本 {version}，升级后需重新授权"),
            None => "安装审核 · 安装后仍需授权和启用".to_string(),
        };
        let body = section(format!("review-{}", review.request))
            .child(signature(
                ui,
                &review.publisher,
                review.fingerprint.as_deref(),
            ))
            .child(path(ui, &format!("来源 · {}", review.source.display())))
            .child(ui.text("请求的能力").font_weight(FontWeight::SEMIBOLD))
            .when(review.capabilities.is_empty(), |el| {
                el.child(ui.caption("未请求额外能力"))
            })
            .children(
                review
                    .capabilities
                    .iter()
                    .map(|cap| ability(ui, cap).flex_none()),
            )
            .children(
                review
                    .warnings
                    .iter()
                    .map(|message| ui.caption(message.clone())),
            );
        column()
            .min_h_0()
            .flex_1()
            .gap(px(16.))
            .child(ui.text(subtitle).text_color(rgb(ui.lilac)))
            .child(heading(
                ui,
                &review.title,
                review.id.as_str(),
                &review.version,
            ))
            .child(body)
            .when(!self.plugins.busy(), |el| {
                el.child(
                    row()
                        .gap(px(8.))
                        .justify_end()
                        .child(command(
                            "discard-package",
                            "取消",
                            ButtonStyle::Quiet,
                            Act::Discard(review.request),
                            cx,
                        ))
                        .child(command(
                            "install-package",
                            if updating {
                                "确认升级"
                            } else {
                                "确认安装"
                            },
                            ButtonStyle::Primary,
                            Act::Install(review.request),
                            cx,
                        )),
                )
            })
    }

    pub(super) fn plugin_detail(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let editing = self
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(key, _)| key == &card.key);
        let mut body = section(format!("plugin-info-{}-{editing}", card.key.id))
            .child(signature(
                ui,
                &card.publisher,
                card.signer.as_ref().map(|key| key.fingerprint.as_str()),
            ))
            .when_some(card.signer.as_ref(), |el, signer| {
                el.when(!self.live.recovery.plugins_paused(), |el| {
                    el.child(self.signer_controls(card, signer, cx))
                })
            })
            .when_some(card.source.as_ref(), |el, source| {
                el.child(path(ui, &format!("来源 · {source}")))
            })
            .child(path(
                ui,
                &format!("安装位置 · {}", card.directory.display()),
            ));
        if let Some(failure) = &card.failure {
            body = body.child(ui.text(failure.clone()).text_color(rgb(ui.danger)));
        }
        if card.active && !self.plugins.busy() && self.plugins.confirm.is_none() {
            if card.has_view {
                let key = card.key.clone();
                body = body.child(
                    row().child(
                        ui.button("open-plugin", "打开插件", ButtonStyle::Primary)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.focus_page(window, cx);
                                this.open_surface(key.clone(), cx);
                            })),
                    ),
                );
            }
            let key = card.key.clone();
            body = body.child(
                row().child(
                    ui.button("sync-plugin", "同步到设备", ButtonStyle::Quiet)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_page(window, cx);
                            this.plugins.clear_draft();
                            this.plugins.error = None;
                            this.plugins.choosing = Some(key.clone());
                            cx.notify();
                        })),
                ),
            );
        }
        body = body.child(self.capabilities(card, cx));
        column()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .child(
                row()
                    .gap(px(12.))
                    .justify_between()
                    .child(heading(
                        ui,
                        &card.title,
                        card.key.id.as_str(),
                        &card.version,
                    ))
                    .child(state(ui, card)),
            )
            .child(body)
            .when(!self.plugins.busy(), |el| {
                el.child(self.decisions(card, cx))
            })
    }
}
