mod review;
use super::*;

fn unavailable(lang: synra_host::Language, name: &str) -> String {
    crate::localized!(
        lang,
        "此设备不支持组件 {name}，无法打开插件窗口。后台功能仍需授权。",
        "This device lacks {name}. The plugin window is unavailable. Background features still require permission."
    )
}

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
    pub(super) fn plugin_detail(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let editing = self
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(key, _)| key == &card.key);
        let mut body = section(format!("plugin-info-{}-{editing}", card.key.id))
            .track_scroll(&self.plugins.scroll)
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
                el.child(focus_row(
                    &self.plugins.scroll,
                    "plugin-signer",
                    self.signer_controls(signer, cx),
                ))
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
        if let Some(name) = card.missing_view_component {
            body = body.child(ui.text(unavailable(lang, name)).text_color(rgb(ui.warn)));
        }
        if let Some(failure) = &card.failure {
            body = body.child(ui.text(failure.clone()).text_color(rgb(ui.danger)));
        }
        if card.can_sync() && !self.plugins.busy() && self.plugins.confirm.is_none() {
            if card.can_open() {
                let key = card.key.clone();
                body = body.child(focus_row(
                    &self.plugins.scroll,
                    "plugin-open-row",
                    row().flex_none().child(
                        ui.button(
                            "open-plugin",
                            lang.text("打开插件", "Open plugin"),
                            ButtonStyle::Primary,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.open_surface(key.clone(), window, cx);
                            },
                        )),
                    ),
                ));
            }
            let key = card.key.clone();
            body = body.child(focus_row(
                &self.plugins.scroll,
                "plugin-sync-row",
                row().flex_none().child(
                    ui.button(
                        "sync-plugin",
                        lang.text("同步到设备", "Sync to device"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_sync(key.clone(), window, cx);
                    })),
                ),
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
                el.child(self.decisions(card, cx))
                    .when(!editing && self.plugins.confirm.is_none(), |el| {
                        el.child(audit::tools(card, self.live.recovery.plugins_paused(), cx))
                    })
            })
    }
}
