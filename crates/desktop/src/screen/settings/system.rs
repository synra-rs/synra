mod receipts;
use super::*;
use crate::resident::login::{Action, Status};
use synra_host::Language;

fn section(ui: &Palette, name: &'static str, detail: &'static str) -> Div {
    column()
        .flex_1()
        .min_w_0()
        .gap(px(6.))
        .child(ui.text(name).font_weight(FontWeight::SEMIBOLD))
        .child(ui.caption(detail))
}

fn rule(ui: &Palette) -> Div {
    div().h(px(1.)).bg(rgb(ui.line))
}

impl Workspace {
    pub(super) fn system_page(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let Some(controls) = &self.controls else {
            return div();
        };
        let heading = row()
            .gap(px(12.))
            .child(title(ui, lang.text("系统入口", "Windows integration")))
            .child(ui.status(lang.text("当前用户", "Current user"), Tone::Accent))
            .child(div().flex_1())
            .child(
                ui.button(
                    "back-system",
                    lang.text("返回设置", "Back to settings"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.show_system(false, w, cx))),
            );
        let tray_detail = if controls.tray {
            lang.text(
                "关闭主窗后保留托盘图标，可从菜单恢复或退出。",
                "Closing the window keeps Synra in the tray. Use its menu to reopen or quit.",
            )
        } else {
            lang.text(
                "托盘不可用。关闭主窗将退出 Synra。",
                "Tray unavailable. Closing the window quits Synra.",
            )
        };
        let tray = row()
            .gap(px(14.))
            .child(section(
                ui,
                lang.text("系统托盘", "System tray"),
                tray_detail,
            ))
            .child(availability(ui, controls.tray, lang))
            .when(!controls.tray, |el| {
                let caption = retry(lang, self.system.tray_failed);
                el.child(
                    ui.button("retry-tray", caption, ButtonStyle::Quiet)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.focus_page(w, cx);
                            this.retry_tray(cx);
                        })),
                )
            });
        let shortcut_detail = if controls.shortcut {
            lang.text(
                "按 Ctrl + Shift + Space 显示主窗口。",
                "Press Ctrl + Shift + Space to show Synra.",
            )
        } else {
            lang.text(
                "无法注册 Ctrl + Shift + Space。若被其他应用占用，请释放后重试。",
                "Could not register Ctrl + Shift + Space. If another app uses it, release it and retry.",
            )
        };
        let shortcut = row()
            .gap(px(14.))
            .child(section(
                ui,
                lang.text("唤醒快捷键", "Global shortcut"),
                shortcut_detail,
            ))
            .child(availability(ui, controls.shortcut, lang))
            .when(!controls.shortcut, |el| {
                let caption = retry(lang, self.system.shortcut_failed);
                el.child(
                    ui.button("retry-shortcut", caption, ButtonStyle::Quiet)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.focus_page(w, cx);
                            this.retry_shortcut(cx);
                        })),
                )
            });
        let follow = |id: &'static str, row| focus_row(&self.settings.system_scroll, id, row);
        let content = column()
            .gap(px(18.))
            .p(px(22.))
            .child(follow("system-heading", heading))
            .child(rule(ui))
            .child(follow("system-login", self.login_controls(lang, cx)))
            .child(rule(ui))
            .child(follow(
                "system-receipt",
                self.receipt_controls(lang, controls.tray, cx),
            ))
            .child(rule(ui))
            .child(follow("system-tray", tray))
            .child(rule(ui))
            .child(follow("system-shortcut", shortcut));
        panel(ui).flex_1().child(
            div()
                .id("system-scroll")
                .track_scroll(&self.settings.system_scroll)
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .child(content),
        )
    }

    fn login_controls(&self, lang: Language, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let report = self.system.report;
        let status = report.map(|r| r.status);
        let (label, tone) = match status {
            None => (lang.text("正在检查…", "Checking…"), Tone::Neutral),
            Some(Status::Absent) => (lang.text("未注册", "Not registered"), Tone::Neutral),
            Some(Status::Registered) => (lang.text("已注册", "Registered"), Tone::Good),
            Some(Status::Conflict) => (lang.text("注册冲突", "Conflict"), Tone::Warning),
            Some(Status::Unavailable) => (lang.text("读取失败", "Read failed"), Tone::Warning),
            Some(Status::UnsupportedPath) => {
                (lang.text("路径不支持", "Unsupported path"), Tone::Warning)
            }
        };
        let detail = match status {
            Some(Status::Conflict) => lang.text(
                "同名启动项指向其他路径或命令。请先核对旧安装，Synra 不会覆盖或删除它。",
                "This entry uses a different path or command. Check the previous installation. Synra will leave the entry intact.",
            ),
            Some(Status::Unavailable) => lang.text(
                "无法读取启动项。请检查 Windows 权限后刷新。",
                "Cannot read the startup entry. Check Windows permissions and refresh.",
            ),
            Some(Status::UnsupportedPath) => lang.text(
                "当前程序路径无效或过长，请将 Synra 安装到较短的路径。",
                "The executable path is invalid or too long. Install Synra at a shorter path.",
            ),
            _ => lang.text(
                "注册后，登录 Windows 时会打开此程序的默认资料。适用于当前用户的所有资料。",
                "Register this copy of Synra to open the default profile at sign-in. This setting applies across profiles.",
            ),
        };
        let change = match status {
            Some(Status::Absent) => Some((
                Action::Register,
                lang.text("注册登录启动", "Register at sign-in"),
            )),
            Some(Status::Registered) => {
                Some((Action::Remove, lang.text("移除启动项", "Remove entry")))
            }
            _ => None,
        };
        column()
            .gap(px(10.))
            .child(
                row()
                    .gap(px(12.))
                    .child(section(
                        ui,
                        lang.text("登录启动", "Launch at sign-in"),
                        detail,
                    ))
                    .child(ui.status(label, tone)),
            )
            .when(report.is_some_and(|r| r.failed), |el| {
                el.child(
                    ui.caption(lang.text(
                        "变更未确认，请检查权限或路径后刷新。",
                        "Change not confirmed. Check permissions and the path, then refresh.",
                    ))
                    .text_color(rgb(ui.warn)),
                )
            })
            .child(ui.caption(lang.text(
                "Windows 可能单独禁用已注册的启动项，请在系统设置中核对。",
                "Windows can disable a registered app. Check its permission in Startup apps.",
            )))
            .child(
                row()
                    .gap(px(8.))
                    .when_some(change, |el, (action, text)| {
                        el.child(
                            ui.button("login-change", text, ButtonStyle::Selected)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.focus_page(w, cx);
                                    this.login_action(action, cx)
                                })),
                        )
                    })
                    .when(report.is_some(), |el| {
                        el.child(
                            ui.button(
                                "login-refresh",
                                lang.text("刷新", "Refresh"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_page(w, cx);
                                this.login_action(Action::Refresh, cx)
                            })),
                        )
                    })
                    .child(
                        ui.button(
                            "windows-startup-apps",
                            lang.text("Windows 启动应用", "Windows startup apps"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(|_, _, cx| cx.open_url("ms-settings:startupapps")),
                    ),
            )
    }
}

fn availability(ui: &Palette, available: bool, lang: Language) -> Div {
    if available {
        ui.status(lang.text("可用", "Available"), Tone::Good)
    } else {
        ui.status(lang.text("不可用", "Unavailable"), Tone::Warning)
    }
}

fn retry(lang: Language, failed: bool) -> &'static str {
    if failed {
        lang.text("仍不可用，再试一次", "Still unavailable. Retry")
    } else {
        lang.text("重试", "Retry")
    }
}
