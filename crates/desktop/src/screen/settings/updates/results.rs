use super::*;

impl Workspace {
    pub(super) fn update_results(
        &self,
        library: &PluginLibrary,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let updates = self.settings.updates.as_ref();
        let pending = updates.and_then(|u| u.checking.as_ref());
        let target = updates.and_then(|u| u.target());
        let hint = lang.text(
            "检查会将所选插件 ID 发送至已配置来源。结果来自来源声明，安装前仍须核验。",
            "Checks send the plugin ID to configured sources. Review the signed package before installing.",
        );
        let mut body = column()
            .gap(px(10.))
            .child(
                ui.text(lang.text("手动检查", "Manual checks"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(ui.caption(hint));
        let installed = if let Some(key) = target {
            let Some(plugin) = library
                .find_by_id(key.id.as_str())
                .filter(|card| &card.key == key)
            else {
                return body.child(
                    ui.text(lang.text(
                        "插件已变化，请返回插件页重新选择。",
                        "Plugin changed. Return to Plugins and select it again.",
                    ))
                    .text_color(rgb(ui.warn)),
                );
            };
            std::slice::from_ref(plugin)
        } else {
            library.installed.as_slice()
        };
        if updates.is_some_and(|u| u.cancelled) {
            body = body.child(ui.caption(lang.text(
                "检查已取消，上次结果保持不变。",
                "Check cancelled. Previous results are unchanged.",
            )));
        }
        if installed.is_empty() {
            return body.child(ui.caption(lang.text("暂无已安装插件。", "No plugins installed.")));
        }
        // Both lists are published in plugin ID order. Start at the selected
        // ID for a detail page, then advance at most once per stored result.
        let first = library
            .checks
            .partition_point(|c| c.plugin_id.as_str() < installed[0].key.id.as_str());
        let mut checks = library.checks[first..].iter().peekable();
        for plugin in installed {
            let key = plugin.key.clone();
            let id = plugin.key.id.as_str();
            let sources = library.sources.clone();
            let mut detail = column()
                .min_w_0()
                .flex_1()
                .gap(px(6.))
                .child(ui.text(format!("{id}  ·  {}", plugin.version)).truncate());
            let mut actions = row().gap(px(8.));
            while checks
                .next_if(|check| check.plugin_id.as_str() < id)
                .is_some()
            {}
            if let Some(check) = checks.next_if(|check| check.plugin_id == id) {
                let result = match &check.available {
                    Some(version) => crate::localized!(
                        lang,
                        "上次检查发现 {version}",
                        "Last check found {version}"
                    ),
                    None => lang
                        .text("上次检查未发现更新", "No newer version at last check")
                        .to_owned(),
                };
                detail = detail.child(ui.caption(result).truncate());
                if let Some(version) = check.available.as_ref() {
                    let blocked = match &plugin.signer {
                        None => Some(
                            lang.text("未签名，请用本地包升级。", "Unsigned. Use a local package."),
                        ),
                        Some(signer) if library.fingerprint_revoked(&signer.fingerprint) => {
                            Some(lang.text("密钥已吊销", "Signing key revoked"))
                        }
                        _ if plugin.enabled || plugin.active => {
                            Some(lang.text("请先在插件页停用。", "Disable in Plugins first."))
                        }
                        _ if library.review.is_some() => Some(
                            lang.text("请先处理已有审核。", "Finish the pending review first."),
                        ),
                        _ => None,
                    };
                    if let Some(reason) = blocked {
                        detail = detail.child(ui.caption(reason).text_color(rgb(ui.warn)));
                    } else {
                        let status = check.clone();
                        let target = key.clone();
                        let style = if enabled {
                            ButtonStyle::Selected
                        } else {
                            ButtonStyle::Disabled
                        };
                        let label = lang.text("下载并审核", "Download & review");
                        let button = ui
                            .button(format!("download-{id}"), label, style)
                            .aria_label(format!("{label} · {id} {version}"))
                            .when(enabled, |b| {
                                b.on_click(cx.listener(move |this, _, w, cx| {
                                    this.review_update(target.clone(), status.clone(), w, cx);
                                }))
                            });
                        actions = actions.child(button);
                    }
                }
                if !check.added.is_empty() {
                    let names = check.added.join(", ");
                    detail = detail.child(
                        ui.caption(crate::localized!(
                            lang,
                            "声明新增权限  ·  {names}",
                            "New permissions listed  ·  {names}"
                        ))
                        .text_color(rgb(ui.warn))
                        .truncate(),
                    );
                }
            }
            let button = if let Some(request) = pending.filter(|p| p.key == key) {
                let ticket = request.ticket.clone();
                let cancelled = ticket.cancelled();
                ui.button(
                    format!("cancel-check-{id}"),
                    if cancelled {
                        lang.text("正在取消…", "Cancelling…")
                    } else {
                        lang.text("取消检查", "Cancel check")
                    },
                    if cancelled {
                        ButtonStyle::Disabled
                    } else {
                        ButtonStyle::Quiet
                    },
                )
                .aria_label(crate::localized!(
                    lang,
                    "取消检查 · {id}",
                    "Cancel check · {id}"
                ))
                .when(!cancelled, |b| {
                    b.on_click(cx.listener(move |this, _, w, cx| {
                        this.cancel_check(&ticket, w, cx);
                    }))
                })
            } else {
                let label = lang.text("检查更新", "Check now");
                ui.button(
                    format!("check-{id}"),
                    label,
                    if enabled {
                        ButtonStyle::Quiet
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .aria_label(format!("{label} · {id}"))
                .when(enabled, |b| {
                    b.on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_page(w, cx);
                        this.check_update(key.clone(), sources.clone(), cx)
                    }))
                })
            };
            body = body.child(focus_row(
                &self.settings.updates_scroll,
                format!("updates-row-{id}"),
                row()
                    .gap(px(12.))
                    .child(detail)
                    .child(actions.child(button)),
            ));
        }
        body
    }
}
