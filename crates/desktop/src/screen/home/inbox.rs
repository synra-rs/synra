use super::*;
use crate::live::inbox::{Browse, Failure, Inbox};
use crate::screen::transfer::bytes;

impl Workspace {
    pub(crate) fn inbox_panel(&self, inbox: &Inbox, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let nav = |id: &'static str, label: &'static str, action, cx: &mut Context<Self>| {
            ui.button(id, label, ButtonStyle::Quiet)
                .on_click(cx.listener(move |this, _, w, cx| this.browse_inbox(action, w, cx)))
        };
        let page = inbox.cursors.len() + 1;
        let header = row()
            .gap(px(8.))
            .child(title(ui, lang.text("收件箱", "Inbox")))
            .child(div().flex_1())
            .when(!inbox.busy(), |el| {
                el.child(nav(
                    "inbox-refresh",
                    lang.text("刷新", "Refresh"),
                    Browse::First,
                    cx,
                ))
            })
            .child(
                ui.button(
                    "inbox-back",
                    if self.guest.is_some() {
                        lang.text("返回插件", "Back to plugin")
                    } else {
                        lang.text("返回首页", "Back home")
                    },
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.close_inbox(w, cx))),
            );
        let mut body = panel(ui)
            .flex_1()
            .min_w_0()
            .p(px(22.))
            .gap(px(16.))
            .child(header);
        if inbox.busy() {
            body = body.child(ui.caption(lang.text("正在读取…", "Loading…")));
        }
        if let Some(error) = inbox.error {
            let message = match error {
                Failure::Listing => lang.text(
                    "无法读取收件箱，请刷新重试。",
                    "Could not read the inbox. Refresh to retry.",
                ),
                Failure::Missing => lang.text(
                    "文件已变化或不可用，请刷新。",
                    "File changed or unavailable. Refresh the inbox.",
                ),
            };
            body = body.child(ui.text(message).text_color(rgb(ui.danger)));
        }
        let tasks = self
            .live
            .snapshot
            .as_ref()
            .map(|s| &*s.transfers)
            .unwrap_or_default();
        let mut files = column()
            .id(("inbox-page", page))
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .gap(px(10.));
        for (pending, heading) in [
            (true, lang.text("待处理", "Pending")),
            (false, lang.text("传输中", "In progress")),
        ] {
            let rows = tasks
                .iter()
                .filter(|t| t.status.active() && t.status.awaiting() == pending);
            if rows.clone().next().is_some() {
                files = files
                    .child(ui.text(heading).font_weight(FontWeight::SEMIBOLD))
                    .children(rows.map(|t| self.transfer_card(t, false, cx)));
            }
        }
        files = files.child(
            ui.text(lang.text("已完成", "Completed"))
                .font_weight(FontWeight::SEMIBOLD),
        );
        if inbox.files.is_empty() && !inbox.busy() && inbox.error.is_none() {
            files =
                files.child(ui.caption(lang.text("没有已保存的附件。", "No saved attachments.")));
        }
        let files = files.children(inbox.files.iter().map(|file| {
            let id = file.id;
            let label = lang.text("在文件夹中显示", "Show in folder");
            row()
                .flex_none()
                .gap(px(10.))
                .pb(px(10.))
                .border_b_1()
                .border_color(rgb(ui.line))
                .child(
                    column()
                        .min_w_0()
                        .flex_1()
                        .gap(px(4.))
                        .child(ui.text(file.name.to_string()).truncate())
                        .child(ui.caption(bytes(file.size))),
                )
                .child(
                    ui.button(format!("locate-{id}"), label, ButtonStyle::Quiet)
                        .aria_label(format!("{label} · {}", file.name))
                        .on_click(cx.listener(move |this, _, w, cx| this.reveal_saved(id, w, cx))),
                )
        }));
        let history = tasks.iter().filter(|t| {
            !t.status.active() && (t.is_plugin() || t.status != synra_host::TransferState::Received)
        });
        let files = files.when(page == 1 && history.clone().next().is_some(), |el| {
            let mut heading = row()
                .justify_between()
                .child(ui.caption(lang.text("本次接收记录", "This session")));
            if self.guest.is_none() && history.clone().any(|t| t.is_plugin()) {
                heading = heading.child(
                    ui.button(
                        "inbox-plugins",
                        lang.text("管理插件", "Manage plugins"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Plugins, w, cx))),
                );
            }
            el.child(heading)
                .children(history.map(|task| crate::screen::transfer::history(task, cx)))
        });
        let footer = row()
            .gap(px(10.))
            .justify_end()
            .when(page > 1, |el| {
                el.child(nav(
                    "inbox-prev",
                    lang.text("上一页", "Previous"),
                    Browse::Previous,
                    cx,
                ))
            })
            .child(ui.caption(crate::localized!(lang, "第 {page} 页", "Page {page}")))
            .when(inbox.more, |el| {
                el.child(nav(
                    "inbox-next",
                    lang.text("下一页", "Next"),
                    Browse::Next,
                    cx,
                ))
            });
        body.child(files)
            .when(page > 1 || inbox.more, |el| el.child(footer))
    }
}
