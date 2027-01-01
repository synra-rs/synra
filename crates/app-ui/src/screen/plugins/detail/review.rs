use super::*;

impl Workspace {
    pub(in crate::screen::plugins) fn package_review(
        &self,
        review: &PackageReview,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let updating = review.previous.is_some();
        let current = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| s.plugins.review_is_current(review.request));
        let unsupported = review.missing_required_capability();
        let subtitle = match &review.previous {
            Some(version) => crate::localized!(
                lang,
                "升级审核 · 当前版本 {version}，确认后授予本机可用权限并启用",
                "Review upgrade · Installed v{version}. Grant available permissions and enable."
            ),
            None => lang
                .text(
                    "确认后授予下列本机可用权限并启用插件",
                    "Grant the available permissions below and enable the plugin.",
                )
                .to_string(),
        };
        let source = &review.source;
        let body = section(format!("review-{}", review.request))
            .track_scroll(&self.plugins.scroll)
            .child(ui.note("consent-summary", subtitle))
            .child(signature(
                lang,
                ui,
                &review.publisher,
                review.fingerprint.as_deref(),
            ))
            .child(path(
                ui,
                "review-source",
                &crate::localized!(lang, "来源 · {}", "Source · {}", source),
            ))
            .child(
                ui.readable(
                    "capability-heading",
                    lang.text("请求的能力", "Requested capabilities"),
                )
                .font_weight(FontWeight::SEMIBOLD),
            )
            .when(review.capabilities.is_empty(), |el| {
                el.child(ui.note(
                    "no-permissions",
                    lang.text("未请求额外能力", "No additional capabilities requested"),
                ))
            })
            .children(
                review
                    .capabilities
                    .iter()
                    .map(|cap| ability(lang, ui, cap).flex_none()),
            )
            .when_some(review.missing_view_component, |el, name| {
                el.child(
                    ui.readable("unsupported", unavailable(lang, name))
                        .text_color(rgb(ui.warn)),
                )
            })
            .children(
                review
                    .warnings
                    .iter()
                    .enumerate()
                    .map(|(i, message)| ui.note(("review-warning", i), message.clone())),
            );
        column()
            .min_h_0()
            .flex_1()
            .gap(px(if self.layout.short { 4. } else { 12. }))
            .child(heading(
                lang,
                ui,
                &review.title,
                review.id.as_str(),
                &review.version,
            ))
            .child(body)
            .when(unsupported, |el| {
                el.child(
                    ui.readable(
                        "missing-permission",
                        lang.text(
                            "本机缺少必需能力，无法启用此插件。",
                            "A required capability is unavailable on this device.",
                        ),
                    )
                    .text_color(rgb(ui.warn)),
                )
            })
            .when(!current, |el| {
                el.child(
                    ui.readable(
                        "stale-review",
                        lang.text(
                            "审核已失效。请取消后重新检查来源、版本和签名。",
                            "Review expired. Cancel and check the source, version and key again.",
                        ),
                    )
                    .text_color(rgb(ui.warn)),
                )
            })
            .when(!self.plugins.busy(), |el| {
                el.child(
                    synra_ui::action_bar()
                        .flex_wrap()
                        .child(command(
                            "discard-package",
                            lang.text("取消", "Cancel"),
                            ButtonStyle::Quiet,
                            Act::Discard(review.request),
                            cx,
                        ))
                        .when(current && !unsupported, |el| {
                            el.child(command(
                                "install-package",
                                if updating {
                                    lang.text("升级并启用", "Upgrade and enable")
                                } else {
                                    lang.text("安装并启用", "Install and enable")
                                },
                                ButtonStyle::Primary,
                                Act::InstallAndEnable(review.request),
                                cx,
                            ))
                        }),
                )
            })
    }
}
