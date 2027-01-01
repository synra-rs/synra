mod review;
use super::*;

fn unavailable(lang: synra_host::Language, name: &str) -> String {
    crate::localized!(
        lang,
        "此设备不支持组件 {name}，无法打开插件窗口。后台功能仍需授权。",
        "This device lacks {name}. The plugin window is unavailable. Background features still require permission."
    )
}

fn path(ui: &Palette, id: &'static str, value: &str) -> Div {
    ui.note(
        id,
        value.replace('\\', "\\\u{200b}").replace('/', "/\u{200b}"),
    )
}

fn signature(lang: synra_host::Language, ui: &Palette, publisher: &str, key: Option<&str>) -> Div {
    let mut block = column().flex_none().gap(px(6.)).child(ui.note(
        "declared-publisher",
        crate::localized!(
            lang,
            "声明的发布者 · {publisher}",
            "Declared publisher · {publisher}"
        ),
    ));
    if let Some(key) = key {
        block = block
            .child(ui.readable(
                "signing-key",
                crate::localized!(lang, "签名指纹 · {key}", "Signing key · {key}"),
            ))
            .child(ui.note(
                "signature-verified",
                lang.text(
                    "签名已经校验。请与发布者核对指纹。",
                    "Signature verified. Check this fingerprint with the publisher.",
                ),
            ));
    } else {
        block = block.child(
            ui.note(
                "unsigned-warning",
                lang.text(
                    "未签名 · 无法确认发布者身份",
                    "Unsigned · Publisher unverified",
                ),
            )
            .text_color(rgb(ui.warn))
            .bg(rgb(ui.warn_surface))
            .px_2()
            .py_1()
            .rounded(px(8.)),
        );
    }
    block
}

fn heading(lang: synra_host::Language, ui: &Palette, name: &str, id: &str, version: &str) -> Div {
    column()
        .min_w_0()
        .gap(px(4.))
        .child(
            ui.readable("package-title", name.to_owned())
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate(),
        )
        .child(ui.note(
            "review-version",
            crate::localized!(
                lang,
                "{id}  ·  v{version}  ·  Wasm 组件",
                "{id}  ·  v{version}  ·  Wasm component"
            ),
        ))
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
                el.child(ui.caption(description.to_owned()).flex_none())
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
            body = body.child(
                ui.readable("unavailable-component", unavailable(lang, name))
                    .text_color(rgb(ui.warn)),
            );
        }
        let deciding = editing || self.plugins.confirm.is_some();
        body = body.child(ui.divider());
        let permissions = self.capabilities(card, cx);
        if deciding {
            body = body
                .child(ui.section_heading(lang.text("能力授权", "Permissions")))
                .child(permissions);
        } else {
            let available = card.capabilities.iter().filter(|c| c.granted).count();
            let id = format!("{}-{}", card.key.id, card.key.revision);
            let total = card.capabilities.len();
            if total > 0 && (card.failure.is_some() || !card.approved) {
                body = body
                    .child(ui.section_heading(lang.text("能力授权", "Permissions")))
                    .child(permissions);
            } else {
                let summary = if total == 0 {
                    lang.text("未请求", "None").to_owned()
                } else {
                    crate::localized!(
                        lang,
                        "已授权 {available} / {total}",
                        "{available} of {total} granted"
                    )
                };
                body = body.child(synra_ui::Disclosure {
                    states: expansion(lang),
                    id: format!("permissions-{id}"),
                    label: lang.text("能力授权", "Permissions"),
                    summary,
                    content: permissions,
                });
            }
            let files = column()
                .flex_none()
                .gap(px(6.))
                .p_3()
                .rounded(px(10.))
                .bg(rgb(ui.raised))
                .child(ui.readable("id-heading", lang.text("插件 ID", "Plugin ID")))
                .child(ui.note("plugin-id", card.key.id.to_string()))
                .when_some(card.source.as_deref(), |el, source| {
                    el.child(ui.readable("source-heading", lang.text("来源", "Source")))
                        .child(path(ui, "plugin-source", source))
                })
                .child(ui.readable("directory-heading", lang.text("安装位置", "Installed at")))
                .child(path(
                    ui,
                    "plugin-directory",
                    &card.directory.display().to_string(),
                ));
            body = body.child(synra_ui::Disclosure {
                states: expansion(lang),
                id: format!("info-{id}"),
                label: lang.text("安装信息", "Installation"),
                summary: "Wasm".into(),
                content: files,
            });
        }
        column()
            .flex_1()
            .min_h_0()
            .gap(px(if self.layout.short { 4. } else { 12. }))
            .child(
                row()
                    .gap(px(12.))
                    .justify_between()
                    .when(!self.layout.short, |el| {
                        el.child(art::Icon::Plugins.tile(ui))
                    })
                    .child(
                        column()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(
                                ui.readable("plugin-title", card.title.clone())
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate(),
                            )
                            .when(!self.layout.short, |el| {
                                el.child(ui.caption(format!("v{}", card.version)))
                            }),
                    )
                    .child(state(lang, ui, card)),
            )
            .when(!deciding, |panel| {
                let available = !self.plugins.busy()
                    && self.palette.is_none()
                    && self.live.incoming.is_none()
                    && self.live.confirm.is_none();
                panel.child(
                    column()
                        .flex_none()
                        .min_h(px(44.))
                        .justify_center()
                        .when(available, |slot| slot.child(self.plugin_actions(card, cx)))
                        .when(self.plugins.busy(), |slot| {
                            slot.child(ui.caption(lang.text("处理中…", "Working…")))
                        }),
                )
            })
            .child(body)
            .when(!self.plugins.busy() && deciding, |el| {
                el.child(self.decisions(card, cx))
            })
    }
}
