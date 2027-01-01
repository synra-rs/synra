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
            });
        if let Some(name) = card.missing_view_component {
            body = body.child(ui.text(unavailable(lang, name)).text_color(rgb(ui.warn)));
        }
        if let Some(failure) = &card.failure {
            body = body.child(ui.text(failure.clone()).text_color(rgb(ui.danger)));
        }
        body = body
            .child(div().h(px(1.)).flex_none().bg(rgb(ui.line)))
            .child(self.capabilities(card, cx));
        if !editing {
            let mut files = column()
                .flex_none()
                .gap(px(6.))
                .p(px(12.))
                .rounded(px(10.))
                .bg(rgb(ui.raised));
            if let Some(source) = &card.source {
                files = files
                    .child(ui.text(lang.text("来源", "Source")))
                    .child(path(ui, source));
            }
            body = body.child(
                files
                    .child(ui.text(lang.text("安装位置", "Installed at")).mt(px(4.)))
                    .child(path(ui, &card.directory.display().to_string())),
            );
        }
        let deciding = editing || self.plugins.confirm.is_some();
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
            .when(
                !self.plugins.busy()
                    && !deciding
                    && self.palette.is_none()
                    && self.live.incoming.is_none()
                    && self.live.confirm.is_none(),
                |panel| panel.child(self.plugin_actions(card, cx)),
            )
            .child(body)
            .when(!self.plugins.busy() && deciding, |el| {
                el.child(self.decisions(card, cx))
            })
    }
}
