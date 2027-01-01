//! This list is managed locally. The plugin UI can never add an entry.
use super::*;
use synra_host::{MAX_APPLICATIONS, PointerPhase};

impl Workspace {
    pub(super) fn application_controls(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let count = snapshot.applications.len();
        column()
            .gap(px(18.))
            .child(current(cx).caption(format!(
                "{} {count} / {MAX_APPLICATIONS}",
                lang.text("两类程序共用登记名额", "Shared registration slots")
            )))
            .child(self.program_controls(snapshot, false, cx))
            .child(div().h(px(1.)).bg(rgb(current(cx).line)))
            .child(self.program_controls(snapshot, true, cx))
    }

    fn program_controls(
        &self,
        snapshot: &Snapshot,
        file_manager: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let draft = &self.settings.applications;
        let enabled = self.can_edit_applications() && draft.candidate.is_none();
        let (heading, hint) = if file_manager {
            (
                lang.text("其他文件管理器", "Additional file managers"),
                lang.text(
                    "默认文件管理器通常无需登记。请只添加可信的程序。已授权插件可直接发送其中选中的文件，必要时会按 Ctrl+C 并替换剪贴板。程序更新后请移除并重新登记。",
                    "The default file manager usually needs no setup. Add only trusted apps. Authorized plugins can send selected files and may replace the clipboard with Ctrl+C. Remove and register again after updates.",
                ),
            )
        } else {
            (
                lang.text("允许请求启动的应用", "Apps available by request"),
                lang.text(
                    "已授权插件可将登记的文件名和编号分享给已配对设备。每次启动都需要你在首页核对本机路径并确认。更新后请移除并重新登记。",
                    "Authorized plugins can share registered names and IDs with paired devices. Review the local path on Home before each launch. Remove and register again after updates.",
                ),
            )
        };
        let mut card = column()
            .gap(px(10.))
            .child(ui.text(heading).font_weight(FontWeight::SEMIBOLD))
            .child(ui.caption(hint));
        if !file_manager
            && snapshot
                .pointer
                .as_ref()
                .is_some_and(|p| p.phase != PointerPhase::Ended)
        {
            card = card.child(ui.caption(lang.text(
                "结束远程指针会话后可编辑名单。",
                "End remote pointer control to edit this list.",
            )));
        }
        if let Some(error) = &self.settings.error
            && draft.file_manager == file_manager
        {
            card = card.child(ui.text(error.clone()).text_color(rgb(ui.danger)));
        }
        let scroll = &self.settings.scroll;
        if let Some(path) = draft.candidate.clone()
            && draft.file_manager == file_manager
        {
            let original = path.clone();
            let saving = self.settings.saving.is_some();
            return card
                .child(ui.text(path.display().to_string()).whitespace_normal())
                .child(focus_row(
                    scroll,
                    "settings-confirm-application",
                    row()
                        .gap(px(10.))
                        .child(
                            ui.button(
                                "app-register",
                                if file_manager {
                                    lang.text("允许获取选中文件", "Allow selected files")
                                } else {
                                    lang.text("确认登记", "Register app")
                                },
                                if self.can_edit_applications() {
                                    ButtonStyle::Primary
                                } else {
                                    ButtonStyle::Disabled
                                },
                            )
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.confirm_application(&path, w, cx)
                            }))
                            .when(saving, |button| {
                                button.loading(lang.text("登记中…", "Saving…"))
                            }),
                        )
                        .child(
                            ui.button(
                                "app-cancel",
                                lang.text("取消", "Cancel"),
                                if saving {
                                    ButtonStyle::Disabled
                                } else {
                                    ButtonStyle::Quiet
                                },
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if this.settings.saving.is_none()
                                        && this.settings.applications.candidate.as_ref()
                                            == Some(&original)
                                    {
                                        this.settings.applications.candidate = None;
                                        this.settings.error = None;
                                        cx.notify();
                                    }
                                },
                            )),
                        ),
                ));
        }
        for app in snapshot
            .applications
            .iter()
            .filter(|a| a.file_manager == file_manager)
        {
            let id = app.id;
            card = card.child(focus_row(
                scroll,
                format!("settings-app-{id}"),
                row()
                    .gap(px(12.))
                    .child(
                        ui.text(app.name.clone())
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal(),
                    )
                    .child(
                        ui.button(
                            format!("remove-app-{id}"),
                            lang.text("移除", "Remove"),
                            if enabled {
                                ButtonStyle::Quiet
                            } else {
                                ButtonStyle::Disabled
                            },
                        )
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.remove_application(id, w, cx)),
                        ),
                    ),
            ));
        }
        card.child(focus_row(
            scroll,
            if file_manager {
                "settings-choose-manager"
            } else {
                "settings-choose-application"
            },
            row().child(
                ui.button(
                    if file_manager {
                        "choose-manager"
                    } else {
                        "choose-local-app"
                    },
                    if file_manager {
                        lang.text("添加文件管理器…", "Add file manager…")
                    } else {
                        lang.text("选择本机程序…", "Choose a local app…")
                    },
                    if enabled && snapshot.applications.len() < MAX_APPLICATIONS {
                        ButtonStyle::Selected
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .on_click(
                    cx.listener(move |this, _, w, cx| this.pick_application(file_manager, w, cx)),
                ),
            ),
        ))
    }
}
