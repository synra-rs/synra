use super::*;
use synra_host::{PluginAction, PluginLibrary, UpdatePolicy};

mod editor;
mod results;

impl Workspace {
    pub(super) fn updates_page(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let updates = self.settings.updates.as_ref();
        let targeted = updates.is_some_and(|u| u.target().is_some());
        let follow = |id: &'static str, row| focus_row(&self.settings.updates_scroll, id, row);
        let mut body = column().p(px(22.)).gap(px(16.)).child(follow(
            "updates-heading",
            row()
                .gap(px(12.))
                .child(title(ui, lang.text("插件更新", "Plugin updates")))
                .child(div().flex_1())
                .when(
                    self.settings.saving.is_none() && self.settings.destination.is_none(),
                    |el| {
                        el.child(
                            ui.button(
                                "updates-back",
                                if updates.is_some_and(|u| u.returns_to_plugins()) {
                                    lang.text("返回插件", "Back to plugins")
                                } else {
                                    lang.text("返回设置", "Back to settings")
                                },
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.back_from_edit(w, cx))),
                        )
                    },
                ),
        ));
        if let Some(error) = &self.settings.error {
            body = body.child(ui.text(error.clone()).text_color(rgb(ui.warn)));
        }
        if self.settings.source_edit().is_some() {
            body = body.child(follow("updates-editor", self.sources_editor(library, cx)));
        } else if !library.ready {
            body = body
                .child(ui.text(lang.text("暂时无法读取插件列表。", "Plugin list unavailable.")))
                .child(
                    ui.button(
                        "reload-updates",
                        lang.text("刷新", "Refresh"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| {
                            this.plugin_command(PluginAction::Refresh, cx)
                        }),
                    ),
                );
        } else {
            let paused = self.live.recovery.plugins_paused();
            let checking = updates.is_some_and(|u| u.checking.is_some());
            let enabled = !paused && !checking && !self.plugins.busy();
            let sources = library.sources.text();
            let label = match sources {
                None => lang.text(
                    "现有配置无效，请重新填写。",
                    "Invalid configuration. Enter new sources.",
                ),
                Some("") => lang.text(
                    "尚未配置来源。不会访问公共注册表。",
                    "No sources. No public registry is used by default.",
                ),
                Some(urls) => urls,
            };
            if paused {
                body = body.child(ui.status(
                    lang.text("安全模式下只读", "Read only in safe mode"),
                    Tone::Warning,
                ));
            } else if self.plugins.error.is_some() {
                body = body.child(
                    ui.text(lang.text(
                        "策略保存失败。请重试。",
                        "Could not save the policy. Try again.",
                    ))
                    .text_color(rgb(ui.warn)),
                );
            }
            body = body
                .child(follow(
                    "updates-sources",
                    row()
                        .gap(px(12.))
                        .child(
                            column()
                                .gap(px(6.))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    ui.text(if targeted {
                                        lang.text("所有插件共用的来源", "Sources for all plugins")
                                    } else {
                                        lang.text("插件来源", "Sources")
                                    })
                                    .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(ui.caption(label.to_owned()).truncate()),
                        )
                        .child(
                            ui.button(
                                "edit-sources",
                                lang.text("编辑来源", "Edit sources"),
                                if enabled {
                                    ButtonStyle::Quiet
                                } else {
                                    ButtonStyle::Disabled
                                },
                            )
                            .when(enabled, |b| {
                                b.on_click(cx.listener(|this, _, w, cx| this.edit_sources(w, cx)))
                            }),
                        ),
                ))
                .when(!targeted, |el| {
                    el.child(div().h(px(1.)).bg(rgb(ui.line))).child(follow(
                        "updates-policy",
                        self.update_policy(library, enabled, cx),
                    ))
                })
                .child(div().h(px(1.)).bg(rgb(ui.line)))
                .child(self.update_results(
                    library,
                    enabled && sources.is_some_and(|s| !s.is_empty()),
                    cx,
                ));
        }
        panel(ui).flex_1().child(
            div()
                .id("plugin-updates-scroll")
                .track_scroll(&self.settings.updates_scroll)
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .child(body),
        )
    }

    fn update_policy(&self, library: &PluginLibrary, enabled: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let modes = [
            (None, lang.text("关闭", "Off")),
            (
                Some(UpdatePolicy::NotifyOnly),
                lang.text("仅通知", "Notify only"),
            ),
            (
                Some(UpdatePolicy::AutoMinor),
                lang.text("自动小版本", "Auto minor"),
            ),
            (
                Some(UpdatePolicy::AutoAll),
                lang.text("自动全部", "Auto all"),
            ),
        ];
        let hint = lang.text(
            "开启后每天向已配置的来源发送已安装插件 ID。仅自动升级由原受信密钥签名且未新增权限的版本。",
            "Daily checks send installed plugin IDs to configured sources. Automatic updates require trusted keys and no new permissions.",
        );
        let choices = modes.map(|(mode, label)| {
            let active = library.policy == mode;
            let style = if active {
                ButtonStyle::Selected
            } else if enabled {
                ButtonStyle::Quiet
            } else {
                ButtonStyle::Disabled
            };
            ui.button(format!("policy-{mode:?}"), label, style)
                .when(enabled && !active, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.error = None;
                        this.plugin_command(PluginAction::Policy(mode), cx);
                    }))
                })
        });
        column()
            .gap(px(9.))
            .child(
                ui.text(lang.text("后台更新策略", "Background policy"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(ui.caption(hint))
            .child(row().gap(px(8.)).children(choices))
    }
}
