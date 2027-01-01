//! Profile details and edits for the running host only.
#[cfg(windows)]
mod applications;
mod draft;
mod health;
use health::health;
mod language;
mod name;
mod publishers;
mod retention;
#[cfg(windows)]
mod system;
mod theme;
mod updates;
use super::*;
use crate::viewport::{focus_row, scroll_for};
use synra_host::{Host, Snapshot, diagnostics::CAPACITY};

impl Workspace {
    fn local_device_id(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let id = snapshot.local_id;
        let details = row()
            .justify_between()
            .flex_wrap()
            .gap(px(10.))
            .child(current(cx).caption(id.to_string()));
        #[cfg(windows)]
        let details = details.child(self.copy_link_button(id, cx));
        details
    }

    pub(super) fn settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let compact = window.viewport_size().height < px(706.);
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let Some(snapshot) = self.live.snapshot.as_deref() else {
            return self.home(compact, cx);
        };
        #[cfg(windows)]
        if self.settings.system {
            self.settings.scroll = scroll_for(window, "system-scroll");
            return self.system_page(cx);
        }
        if self.settings.updates.is_some() {
            self.settings.scroll = scroll_for(
                window,
                (
                    "updates-scroll",
                    usize::from(self.settings.source_edit().is_some()),
                ),
            );
            return self.updates_page(&snapshot.plugins, cx);
        }
        if let Some(page) = self.settings.publishers {
            self.settings.scroll = scroll_for(
                window,
                format!("publisher-{page}-{}", self.plugins.confirm.is_some()),
            );
            return self.publisher_settings(&snapshot.plugins, page, cx);
        }
        if let Some(log) = &self.settings.diagnostics {
            return panel(ui)
                .flex_1()
                .p(px(20.))
                .gap(px(16.))
                .child(
                    row()
                        .gap(px(12.))
                        .child(title(ui, lang.text("运行诊断", "Diagnostics")))
                        .child(
                            ui.caption(crate::localized!(
                                lang,
                                "仅本次运行  ·  最多 {CAPACITY} 条  ·  不记录名称、路径或输入内容",
                                "This session · Up to {CAPACITY} events · No names, paths or input"
                            ))
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                        )
                        .child(
                            ui.button(
                                "back-settings",
                                lang.text("返回设置", "Back to settings"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.close_diagnostics(w, cx))),
                        ),
                )
                .child(health(ui, snapshot, lang))
                .child(log.clone());
        }
        if self
            .settings
            .editor
            .as_ref()
            .is_some_and(|e| e.kind == crate::workspace::Field::Retention)
        {
            self.settings.scroll = scroll_for(window, "audit-retention");
            return panel(ui).flex_1().p(px(24.)).child(
                column()
                    .id("audit-retention")
                    .track_scroll(&self.settings.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.audit_retention(snapshot, cx)),
            );
        }
        self.settings.scroll = scroll_for(window, "settings-scroll");
        let profile = column()
            .gap(px(4.))
            .child(title(ui, lang.text("本机设置", "This device")).text_size(px(18.)))
            .child(ui.caption(format!(
                "{} · Synra {}",
                lang.text("当前资料", "Current profile"),
                env!("CARGO_PKG_VERSION")
            )));
        let heading = row().flex_wrap().gap(px(6.));
        #[cfg(windows)]
        let heading = heading.when(
            self.controls.is_some() && self.settings.editor.is_none(),
            |el| {
                el.child(
                    ui.button(
                        "open-system",
                        lang.text("系统入口", "Windows integration"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.show_system(true, w, cx))),
                )
            },
        );
        let heading = heading.when(self.settings.editor.is_none(), |el| {
            el.child(
                ui.button(
                    "open-publishers",
                    lang.text("发布者密钥", "Publisher keys"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.publisher_page(Some(0), w, cx))),
            )
            .child(
                ui.button(
                    "open-updates",
                    if snapshot
                        .plugins
                        .checks
                        .iter()
                        .any(|c| c.available.is_some())
                    {
                        lang.text("插件有更新", "Updates available")
                    } else {
                        lang.text("插件更新", "Plugin updates")
                    },
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.open_updates(w, cx))),
            )
        });
        let heading = row()
            .flex_wrap()
            .gap(px(8.))
            .justify_between()
            .child(profile)
            .child(heading);
        let follow = |id: &'static str, content| focus_row(&self.settings.scroll, id, content);
        let page = column()
            .gap(px(if compact { 10. } else { 20. }))
            .px(px(24.))
            .py(px(if compact { 14. } else { 24. }))
            .child(follow("settings-heading", heading))
            .child(follow("settings-theme", self.theme_controls(cx)))
            .child(follow("settings-language", self.language_controls(cx)))
            .child(div().h(px(1.)).bg(rgb(ui.line)))
            .child(follow("settings-name", self.device_name(snapshot, cx)))
            .child(div().h(px(1.)).bg(rgb(ui.line)))
            .child(
                column()
                    .gap(px(9.))
                    .child(
                        ui.text(lang.text("设备 ID", "Device ID"))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(follow("settings-id", self.local_device_id(snapshot, cx)))
                    .child(ui.caption(if snapshot.devices_unavailable() {
                        lang.text(
                            "暂时无法读取配对信息，请在设备页重试。",
                            "Pairings unavailable. Retry on the Devices page.",
                        )
                        .to_owned()
                    } else {
                        crate::localized!(
                            lang,
                            "已配对 {} 台设备  ·  改名不会改变设备 ID 或已有配对。",
                            "Paired devices · {}  ·  Renaming keeps this ID and all pairings.",
                            snapshot.paired_count
                        )
                    })),
            )
            .when(self.settings.editor.is_none(), |el| {
                el.child(div().h(px(1.)).bg(rgb(ui.line))).child(follow(
                    "settings-log",
                    row()
                        .gap(px(12.))
                        .child(
                            column()
                                .flex_1()
                                .gap(px(8.))
                                .child(
                                    ui.text(lang.text("运行诊断", "Diagnostics"))
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(ui.caption(lang.text(
                                    "查看本次运行的宿主事件，可按级别筛选、复制或导出。",
                                    "Filter, copy or export host events from this session.",
                                ))),
                        )
                        .child(
                            ui.button(
                                "open-log",
                                lang.text("查看事件", "View events"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.open_diagnostics(w, cx))),
                        ),
                ))
            })
            .when(
                self.settings.editor.is_none() && snapshot.plugins.ready,
                |el| {
                    el.child(div().h(px(1.)).bg(rgb(ui.line))).child(follow(
                        "settings-retention",
                        self.audit_retention(snapshot, cx),
                    ))
                },
            );
        #[cfg(windows)]
        let page = page.when(self.settings.editor.is_none(), |it| {
            it.child(div().h(px(1.)).bg(rgb(ui.line)))
                .child(self.application_controls(snapshot, cx))
        });
        panel(ui).flex_1().child(
            div()
                .id("settings-scroll")
                .track_scroll(&self.settings.scroll)
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .child(page),
        )
    }
}
