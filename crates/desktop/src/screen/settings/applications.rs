//! This list is managed locally. The plugin UI can never add an entry.
use super::*;
use synra_host::{MAX_APPLICATIONS, PointerPhase};

impl Workspace {
    pub(super) fn application_controls(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let enabled = self.can_edit_applications();
        let count = snapshot.applications.len();
        let mut card = column().gap(px(10.)).child(
            row().gap(px(10.))
                .child(ui.text(lang.text("允许请求启动的应用","Apps available by request")).font_weight(FontWeight::SEMIBOLD))
                .child(ui.caption(format!("{count} / {MAX_APPLICATIONS}")))
        ).child(ui.caption(lang.text(
            "已授权插件可将登记的文件名和编号分享给已配对设备。每次启动都需要你在首页核对本机路径并确认。更新后请移除并重新登记。",
            "Authorized plugins can share registered names and IDs with paired devices. Review the local path on Home before each launch. Remove and register again after updates."
        )));
        if snapshot
            .pointer
            .as_ref()
            .is_some_and(|p| p.phase != PointerPhase::Ended)
        {
            card = card.child(ui.caption(lang.text(
                "结束远程指针会话后可编辑名单。",
                "End remote pointer control to edit this list.",
            )));
        }
        if let Some(error) = &self.settings.error {
            card = card.child(ui.text(error.clone()).text_color(rgb(ui.danger)));
        }
        let scroll = &self.settings.scroll;
        if let Some(path) = self.settings.applications.candidate.clone() {
            let original = path.clone();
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
                                lang.text("确认登记", "Register app"),
                                if enabled {
                                    ButtonStyle::Primary
                                } else {
                                    ButtonStyle::Disabled
                                },
                            )
                            .on_click(cx.listener(
                                move |this, _, w, cx| this.confirm_application(&path, w, cx),
                            )),
                        )
                        .child(
                            ui.button(
                                "app-cancel",
                                lang.text("取消", "Cancel"),
                                ButtonStyle::Quiet,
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
        for app in snapshot.applications.iter() {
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
            "settings-choose-application",
            row().child(
                ui.button(
                    "choose-local-app",
                    lang.text("选择本机程序…", "Choose a local app…"),
                    if enabled && count < MAX_APPLICATIONS {
                        ButtonStyle::Selected
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .on_click(cx.listener(|this, _, w, cx| this.pick_application(w, cx))),
            ),
        ))
    }
}
