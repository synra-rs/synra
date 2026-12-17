use super::*;

fn path(value: &str) -> Div {
    caption(value.replace('\\', "\\\u{200b}").replace('/', "/\u{200b}"))
}

fn signature(publisher: &str, key: Option<&str>) -> Div {
    let mut block = column()
        .flex_none()
        .gap(px(6.))
        .child(caption(format!("声明的发布者 · {publisher}")));
    if let Some(key) = key {
        block = block
            .child(text(format!("签名指纹 · {key}")))
            .child(caption("签名已经校验。请与发布者核对指纹。"));
    } else {
        block = block.child(status("未签名 · 无法确认发布者身份", Tone::Warning));
    }
    block
}

fn heading(name: &str, id: &str, version: &str) -> Div {
    column()
        .min_w_0()
        .gap(px(4.))
        .child(title(name.to_owned()).truncate())
        .child(caption(format!("{id}  ·  v{version}  ·  Wasm 组件")))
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
        let updating = review.previous.is_some();
        let subtitle = match &review.previous {
            Some(version) => format!("升级审核 · 当前版本 {version}，升级后需重新授权"),
            None => "安装审核 · 安装后仍需授权和启用".to_string(),
        };
        let body = section(format!("review-{}", review.request))
            .child(signature(&review.publisher, review.fingerprint.as_deref()))
            .child(path(&format!("来源 · {}", review.source.display())))
            .child(text("请求的能力").font_weight(FontWeight::SEMIBOLD))
            .when(review.capabilities.is_empty(), |el| {
                el.child(caption("未请求额外能力"))
            })
            .children(
                review
                    .capabilities
                    .iter()
                    .map(|cap| ability(cap).flex_none()),
            )
            .children(
                review
                    .warnings
                    .iter()
                    .map(|message| caption(message.clone())),
            );
        column()
            .min_h_0()
            .flex_1()
            .gap(px(16.))
            .child(text(subtitle).text_color(rgb(LILAC)))
            .child(heading(&review.title, review.id.as_str(), &review.version))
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
        let editing = self
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(key, _)| key == &card.key);
        let mut body = section(format!("plugin-info-{}-{editing}", card.key.id))
            .child(signature(
                &card.publisher,
                card.signer.as_ref().map(|key| key.fingerprint.as_str()),
            ))
            .when_some(card.signer.as_ref(), |el, signer| {
                el.child(self.signer_controls(card, signer, cx))
            })
            .when_some(card.source.as_ref(), |el, source| {
                el.child(path(&format!("来源 · {source}")))
            })
            .child(path(&format!("安装位置 · {}", card.directory.display())));
        if let Some(failure) = &card.failure {
            body = body.child(text(failure.clone()).text_color(rgb(DANGER)));
        }
        if card.active && !self.plugins.busy() && self.plugins.confirm.is_none() {
            if card.has_view {
                let key = card.key.clone();
                body = body.child(row().child(
                    button("open-plugin", "打开插件", ButtonStyle::Primary).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.focus_page(window, cx);
                            this.open_surface(key.clone(), cx);
                        },
                    )),
                ));
            }
            let key = card.key.clone();
            body = body.child(row().child(
                button("sync-plugin", "同步到设备", ButtonStyle::Quiet).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.focus_page(window, cx);
                        this.plugins.clear_draft();
                        this.plugins.error = None;
                        this.plugins.choosing = Some(key.clone());
                        cx.notify();
                    },
                )),
            ));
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
                    .child(heading(&card.title, card.key.id.as_str(), &card.version))
                    .child(state(card)),
            )
            .child(body)
            .when(!self.plugins.busy(), |el| {
                el.child(self.decisions(card, cx))
            })
    }
}
