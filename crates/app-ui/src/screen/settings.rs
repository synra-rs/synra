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
        let details = current(cx).setting(
            crate::language::language(cx).text("设备 ID", "Device ID"),
            id.to_string(),
        );
        details.child(self.copy_link_button(id, cx))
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
                .p(px(if self.layout.short {
                    4.
                } else if self.layout.compact {
                    12.
                } else {
                    20.
                }))
                .gap(px(if self.layout.short { 4. } else { 12. }))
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
                .when(!self.layout.short, |el| {
                    el.child(health(ui, snapshot, lang).flex_wrap())
                })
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
        let heading = heading.when_some(cx.try_global::<crate::SystemDialogs>(), |bar, dialogs| {
            let open = dialogs.notifications.clone();
            bar.child(
                ui.button(
                    "notification-settings",
                    lang.text("通知设置", "Notifications"),
                    ButtonStyle::Quiet,
                )
                .on_click(move |_, _, _| open()),
            )
        });
        let common = heading;
        let heading = row()
            .flex_wrap()
            .gap(px(8.))
            .when(self.settings.editor.is_none(), |el| {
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
        let advanced = self.settings.advanced;
        let summary = if snapshot
            .plugins
            .checks
            .iter()
            .any(|c| c.available.is_some())
        {
            lang.text("插件有更新", "Updates available")
        } else {
            lang.text("插件与诊断", "Plugins and diagnostics")
        };
        let follow = |id: &'static str, content| focus_row(&self.settings.scroll, id, content);
        let page = column()
            .gap(px(if compact { 8. } else { 14. }))
            .px(px(if self.layout.compact { 16. } else { 24. }))
            .py(px(if compact { 14. } else { 24. }))
            .child(ui.section_heading(lang.text("常用", "General")))
            .child(follow("settings-theme", self.theme_controls(cx)))
            .child(follow("settings-language", self.language_controls(cx)))
            .child(ui.divider())
            .child(follow("settings-name", self.device_name(snapshot, cx)))
            .child(ui.divider())
            .child(follow("settings-id", self.local_device_id(snapshot, cx)))
            .child(follow("settings-system", common))
            .when(self.settings.editor.is_none(), |el| {
                el.child(ui.divider()).child(follow(
                    "settings-toggle",
                    column().child(
                        ui.disclosure_button(
                            "advanced",
                            lang.text("高级设置", "Advanced settings"),
                            summary.to_owned(),
                            advanced,
                            expansion(lang),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.advanced = !this.settings.advanced;
                            cx.notify();
                        })),
                    ),
                ))
            });
        let page = if advanced && self.settings.editor.is_none() {
            let page = page
                .child(follow("settings-heading", heading))
                .child(ui.divider())
                .child(follow(
                    "settings-log",
                    ui.setting(
                        lang.text("运行诊断", "Diagnostics"),
                        lang.text(
                            "筛选、复制或导出本次运行的事件",
                            "Filter, copy or export events from this session",
                        ),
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
                .when(snapshot.plugins.ready, |el| {
                    el.child(ui.divider()).child(follow(
                        "settings-retention",
                        self.audit_retention(snapshot, cx),
                    ))
                });
            #[cfg(windows)]
            let page = page
                .child(ui.divider())
                .child(self.application_controls(snapshot, cx));
            page.child(ui.caption(format!("Synra {}", env!("CARGO_PKG_VERSION"))))
        } else {
            page
        };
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
