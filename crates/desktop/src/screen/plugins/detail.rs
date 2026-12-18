use super::*;

fn path(ui: &Palette, value: &str) -> Div {
    ui.caption(value.replace('\\', "\\\u{200b}").replace('/', "/\u{200b}"))
}

fn signature(lang: synra_host::Language, ui: &Palette, publisher: &str, key: Option<&str>) -> Div {
    let mut block = column()
        .flex_none()
        .gap(px(6.))
        .child(ui.caption(crate::localized!(
            lang,
            "声明的发布者 · {publisher}",
            "Declared publisher · {publisher}"
        )));
    if let Some(key) = key {
        block = block
            .child(ui.text(crate::localized!(
                lang,
                "签名指纹 · {key}",
                "Signing key · {key}"
            )))
            .child(ui.caption(lang.text(
                "签名已经校验。请与发布者核对指纹。",
                "Signature verified. Check this fingerprint with the publisher.",
            )));
    } else {
        block = block.child(ui.status(
            lang.text(
                "未签名 · 无法确认发布者身份",
                "Unsigned · Publisher unverified",
            ),
            Tone::Warning,
        ));
    }
    block
}

fn heading(lang: synra_host::Language, ui: &Palette, name: &str, id: &str, version: &str) -> Div {
    column()
        .min_w_0()
        .gap(px(4.))
        .child(title(ui, name.to_owned()).truncate())
        .child(ui.caption(crate::localized!(
            lang,
            "{id}  ·  v{version}  ·  Wasm 组件",
            "{id}  ·  v{version}  ·  Wasm component"
        )))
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
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let updating = review.previous.is_some();
        let current = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| s.plugins.review_is_current(review.request));
        let subtitle = match &review.previous {
            Some(version) => crate::localized!(
                lang,
                "升级审核 · 当前版本 {version}，升级后需重新授权",
                "Review upgrade · Installed v{version}. New approval required."
            ),
            None => lang
                .text(
                    "安装审核 · 安装后仍需授权和启用",
                    "Review installation · Approve and enable separately after installing.",
                )
                .to_string(),
        };
        let body = section(format!("review-{}", review.request))
            .child(signature(
                lang,
                ui,
                &review.publisher,
                review.fingerprint.as_deref(),
            ))
            .child(path(
                ui,
                &crate::localized!(lang, "来源 · {}", "Source · {}", review.source),
            ))
            .child(
                ui.text(lang.text("请求的能力", "Requested capabilities"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(review.capabilities.is_empty(), |el| {
                el.child(
                    ui.caption(lang.text("未请求额外能力", "No additional capabilities requested")),
                )
            })
            .children(
                review
                    .capabilities
                    .iter()
                    .map(|cap| ability(lang, ui, cap).flex_none()),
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
                lang,
                ui,
                &review.title,
                review.id.as_str(),
                &review.version,
            ))
            .child(body)
            .when(!current, |el| {
                el.child(
                    ui.text(lang.text(
                        "审核已失效。请取消后重新检查来源、版本和签名。",
                        "Review expired. Cancel and check the source, version and key again.",
                    ))
                    .text_color(rgb(ui.warn)),
                )
            })
            .when(!self.plugins.busy(), |el| {
                el.child(
                    row()
                        .gap(px(8.))
                        .justify_end()
                        .child(command(
                            "discard-package",
                            lang.text("取消", "Cancel"),
                            ButtonStyle::Quiet,
                            Act::Discard(review.request),
                            cx,
                        ))
                        .when(current, |el| {
                            el.child(command(
                                "install-package",
                                if updating {
                                    lang.text("确认升级", "Upgrade")
                                } else {
                                    lang.text("确认安装", "Install")
                                },
                                ButtonStyle::Primary,
                                Act::Install(review.request),
                                cx,
                            ))
                        }),
                )
            })
    }

    pub(super) fn plugin_detail(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let editing = self
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(key, _)| key == &card.key);
        let mut body = section(format!("plugin-info-{}-{editing}", card.key.id))
            .when_some(card.description.as_deref(), |el, description| {
                el.child(
                    ui.caption(description.to_owned())
                        .max_h(px(66.))
                        .overflow_hidden(),
                )
            })
            .child(signature(
                lang,
                ui,
                &card.publisher,
                card.signer.as_ref().map(|key| key.fingerprint.as_str()),
            ))
            .when_some(card.signer.as_ref(), |el, signer| {
                el.child(self.signer_controls(signer, cx))
            })
            .when_some(card.source.as_ref(), |el, source| {
                el.child(path(
                    ui,
                    &crate::localized!(lang, "来源 · {source}", "Source · {source}"),
                ))
            })
            .child(path(
                ui,
                &crate::localized!(
                    lang,
                    "安装位置 · {}",
                    "Installed at · {}",
                    card.directory.display()
                ),
            ));
        if let Some(failure) = &card.failure {
            body = body.child(ui.text(failure.clone()).text_color(rgb(ui.danger)));
        }
        if card.active && !self.plugins.busy() && self.plugins.confirm.is_none() {
            if card.has_view {
                let key = card.key.clone();
                body = body.child(
                    row().child(
                        ui.button(
                            "open-plugin",
                            lang.text("打开插件", "Open plugin"),
                            ButtonStyle::Primary,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.focus_page(window, cx);
                                this.open_surface(key.clone(), cx);
                            },
                        )),
                    ),
                );
            }
            let key = card.key.clone();
            body = body.child(
                row().child(
                    ui.button(
                        "sync-plugin",
                        lang.text("同步到设备", "Sync to device"),
                        ButtonStyle::Quiet,
                    )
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
                        lang,
                        ui,
                        &card.title,
                        card.key.id.as_str(),
                        &card.version,
                    ))
                    .child(state(lang, ui, card)),
            )
            .child(body)
            .when(!self.plugins.busy(), |el| {
                el.child(self.decisions(card, cx)).when(
                    card.has_view
                        && !editing
                        && self.plugins.confirm.is_none()
                        && !self.live.recovery.plugins_paused(),
                    |el| {
                        el.child(command(
                            "favorite-plugin",
                            if card.favorite {
                                lang.text("取消首页收藏", "Remove from favorites")
                            } else {
                                lang.text("收藏到首页", "Add to favorites")
                            },
                            if card.favorite {
                                ButtonStyle::Selected
                            } else {
                                ButtonStyle::Quiet
                            },
                            Act::Favorite(card.key.clone(), !card.favorite),
                            cx,
                        ))
                    },
                )
            })
    }
}
