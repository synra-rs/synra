//! Host-owned signing records outlive individual installations.
use super::*;
use crate::screen::plugins::{cancel, command, publisher_message};
use synra_host::{KeyDecision, Language, PluginAction as Act, PluginLibrary, SigningKey};

const PAGE_SIZE: usize = 5;

impl Workspace {
    pub(super) fn publisher_settings(
        &self,
        library: &PluginLibrary,
        page: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let count = library.publishers.len();
        let pages = count.div_ceil(PAGE_SIZE).max(1);
        let page = page.min(pages - 1);
        let reviewing = matches!(self.plugins.confirm, Some(Act::Publisher(..)));
        let heading = row()
            .gap(px(12.))
            .child(title(ui, lang.text("发布者密钥", "Publisher keys")))
            .child(ui.status(
                crate::localized!(lang, "{count} 条记录", "Keys · {count}"),
                Tone::Accent,
            ))
            .child(div().flex_1())
            .when(!reviewing, |el| {
                el.child(
                    ui.button(
                        "back-keys",
                        lang.text("返回设置", "Back to settings"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.publisher_page(None, w, cx))),
                )
            });
        let scroll = &self.settings.scroll;
        let mut page_body =
            column()
                .gap(px(15.))
                .child(focus_row(scroll, "publisher-heading", heading));
        if let Some(action @ Act::Publisher(request, signer, choice)) =
            self.plugins.confirm.as_ref()
        {
            let current = library.ready
                && library.publisher_request == *request
                && library.publishers.contains(signer);
            page_body = page_body
                .child(key_detail(ui, signer, library, lang))
                .child(
                    ui.text(if current {
                        publisher_message(lang, *choice)
                    } else {
                        lang.text(
                            "插件列表已变化，请取消并重新核对。",
                            "The plugin list changed. Cancel and review again.",
                        )
                    })
                    .text_color(rgb(ui.warn)),
                )
                .child(focus_row(
                    scroll,
                    "publisher-confirm",
                    row()
                        .justify_end()
                        .gap(px(10.))
                        .child(cancel(cx))
                        .when(current, |el| {
                            el.child(command(
                                "apply-key",
                                match choice {
                                    KeyDecision::Revoked => lang.text("确认吊销", "Revoke key"),
                                    KeyDecision::Seen => lang.text("确认重置", "Reset trust"),
                                    KeyDecision::Trusted => lang.text("确认信任", "Trust key"),
                                },
                                ButtonStyle::Selected,
                                action.clone(),
                                cx,
                            ))
                        }),
                ));
        } else if library.error.is_some() {
            page_body = page_body
                .child(ui.text(lang.text(
                    "无法读取发布者密钥，请刷新重试。",
                    "Could not load publisher keys. Refresh to try again.",
                )))
                .when(!self.plugins.busy(), |el| {
                    el.child(command(
                        "refresh-keys",
                        lang.text("刷新", "Refresh"),
                        ButtonStyle::Quiet,
                        Act::Refresh,
                        cx,
                    ))
                });
        } else if !library.ready {
            page_body = page_body.child(ui.caption(lang.text("正在读取…", "Loading…")));
        } else {
            page_body = page_body.child(ui.caption(lang.text(
                "卸载插件后仍保留本机密钥决定。信任发布者不授予插件权限，也不会启用插件。",
                "Key decisions stay on this device after uninstall. Trusting a publisher grants no permissions and never enables a plugin.",
            )));
            if self.live.recovery.plugins_paused() {
                page_body = page_body.child(ui.caption(lang.text(
                    "安全模式下仅可查看密钥。",
                    "Keys are read-only in safe mode.",
                )));
            }
            if self.plugins.busy() {
                page_body = page_body.child(ui.caption(lang.text("正在处理…", "Working…")));
            } else if self.plugins.error.is_some() {
                page_body = page_body.child(
                    ui.text(lang.text(
                        "未能完成变更。请重新核对记录和指纹。",
                        "Could not complete the change. Review the records and fingerprint again.",
                    ))
                    .text_color(rgb(ui.warn)),
                );
            }
            if count == 0 {
                page_body = page_body.child(ui.text(lang.text(
                    "暂无密钥记录。安装已签名的插件后可在这里核对指纹。",
                    "No keys yet. Install a signed plugin to review its fingerprint here.",
                )));
            }
            if pages > 1 {
                page_body = page_body.child(focus_row(
                    scroll,
                    "publisher-pages",
                    pager(page, pages, lang, cx),
                ));
            }
            for (index, key) in library
                .publishers
                .iter()
                .enumerate()
                .skip(page * PAGE_SIZE)
                .take(PAGE_SIZE)
            {
                page_body = page_body.child(focus_row(
                    scroll,
                    ("publisher", index),
                    column()
                        .gap(px(10.))
                        .flex_none()
                        .child(div().h(px(1.)).bg(rgb(ui.line)))
                        .child(key_detail(ui, key, library, lang))
                        .child(self.signer_controls(key, cx)),
                ));
            }
        }
        panel(ui).flex_1().p(px(22.)).child(
            div()
                .id(("publisher-scroll", page * 2 + usize::from(reviewing)))
                .min_h_0()
                .flex_1()
                .track_scroll(scroll)
                .overflow_y_scroll()
                .child(page_body),
        )
    }
}

fn key_detail(ui: &Palette, key: &SigningKey, library: &PluginLibrary, lang: Language) -> Div {
    let affected: Vec<_> = library
        .installed
        .iter()
        .filter(|card| {
            card.signer
                .as_ref()
                .is_some_and(|signer| signer.fingerprint == key.fingerprint)
        })
        .map(|card| card.key.id.as_str())
        .collect();
    let related = if affected.is_empty() {
        lang.text(
            "本机没有使用此密钥的插件",
            "No installed plugins use this key",
        )
        .to_owned()
    } else {
        crate::localized!(
            lang,
            "使用此密钥的插件 · {}",
            "Signed with this key · {}",
            affected.join(", ")
        )
    };
    let mut detail = column()
        .gap(px(6.))
        .child(
            ui.text(key.publisher.clone())
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(ui.text(crate::localized!(
            lang,
            "指纹 · {}",
            "Fingerprint · {}",
            key.fingerprint
        )))
        .child(ui.caption(related));
    if key.decision != KeyDecision::Revoked && library.fingerprint_revoked(&key.fingerprint) {
        detail = detail.child(
            ui.caption(lang.text(
                "另一条记录已吊销此指纹，使用此密钥的插件无法启动。",
                "Another record revokes this fingerprint. Plugins using this key cannot run.",
            ))
            .text_color(rgb(ui.warn)),
        );
    }
    detail
}

fn pager(page: usize, pages: usize, lang: Language, cx: &mut Context<Workspace>) -> Div {
    let ui = current(cx);
    row()
        .gap(px(12.))
        .child(ui.caption(format!("{} / {pages}", page + 1)))
        .when(page > 0, |el| {
            el.child(
                ui.button(
                    "prev-keys",
                    lang.text("上一页", "Previous"),
                    ButtonStyle::Quiet,
                )
                .on_click(
                    cx.listener(move |this, _, w, cx| this.publisher_page(Some(page - 1), w, cx)),
                ),
            )
        })
        .when(page + 1 < pages, |el| {
            el.child(
                ui.button("next-keys", lang.text("下一页", "Next"), ButtonStyle::Quiet)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.publisher_page(Some(page + 1), w, cx)
                    })),
            )
        })
}
