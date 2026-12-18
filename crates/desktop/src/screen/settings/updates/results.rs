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
        let pending = self
            .settings
            .updates
            .as_ref()
            .and_then(|u| u.checking.as_ref());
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
        if library.installed.is_empty() {
            return body.child(ui.caption(lang.text("暂无已安装插件。", "No plugins installed.")));
        }
        let checks: std::collections::HashMap<_, _> = library
            .checks
            .iter()
            .map(|c| (c.plugin_id.as_str(), c))
            .collect();
        for plugin in &library.installed {
            let key = plugin.key.clone();
            let id = key.id.as_str();
            let sources = library.sources.clone();
            let mut detail = column()
                .min_w_0()
                .flex_1()
                .gap(px(6.))
                .child(ui.text(format!("{id}  ·  {}", plugin.version)).truncate());
            let mut actions = row().gap(px(8.));
            if let Some(check) = checks.get(id) {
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
                        let status = (*check).clone();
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
            let busy = pending.is_some_and(|(selected, _)| selected == &key);
            let label = if busy {
                lang.text("检查中…", "Checking…")
            } else {
                lang.text("检查更新", "Check now")
            };
            let button = ui
                .button(
                    format!("check-{id}"),
                    label,
                    if enabled {
                        ButtonStyle::Quiet
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .when(enabled, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        this.check_update(key.clone(), sources.clone(), cx)
                    }))
                });
            body = body.child(
                row()
                    .gap(px(12.))
                    .child(detail)
                    .child(actions.child(button)),
            );
        }
        body
    }
}
