use gpui::{Stateful, relative};
use synra_host::{Transfer, TransferAction as Action, TransferState::*};

use super::*;

pub(super) fn bytes(value: u64) -> String {
    match value {
        0..1024 => format!("{value} B"),
        1024..1048576 => format!("{:.1} KiB", value as f64 / 1024.),
        _ => format!("{:.1} MiB", value as f64 / 1048576.),
    }
}

fn badge(ui: &Palette, task: &Transfer, lang: synra_host::Language) -> Div {
    let (label, tone) = match task.status {
        Pending => (lang.text("等待确认", "Pending"), Tone::Warning),
        Receiving if task.received == task.total && task.total > 0 => {
            (lang.text("正在校验", "Verifying"), Tone::Accent)
        }
        Receiving => (lang.text("接收中", "Receiving"), Tone::Accent),
        Cancelling => (lang.text("正在取消", "Canceling"), Tone::Neutral),
        Received => (lang.text("已接收", "Received"), Tone::Good),
        Declined => (lang.text("已拒绝", "Declined"), Tone::Neutral),
        Expired => (lang.text("已超时", "Expired"), Tone::Neutral),
        Cancelled => (lang.text("已取消", "Canceled"), Tone::Neutral),
        StorageFull => (lang.text("空间不足", "Storage full"), Tone::Warning),
        WriteDenied => (lang.text("无法写入", "Write denied"), Tone::Warning),
        StorageFailed => (lang.text("保存失败", "Save failed"), Tone::Warning),
        Failed => (lang.text("接收失败", "Failed"), Tone::Warning),
    };
    ui.status(label, tone)
}

fn progress(ui: &Palette, task: &Transfer) -> Div {
    let fraction = task.received as f32 / task.total.max(1) as f32;
    column()
        .gap(px(8.))
        .child(ui.caption(format!("{} / {}", bytes(task.received), bytes(task.total))))
        .child(
            div()
                .h(px(6.))
                .bg(rgb(ui.line))
                .rounded_full()
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction.clamp(0., 1.)))
                        .bg(rgb(ui.primary)),
                ),
        )
}

fn title_for(task: &Transfer, lang: synra_host::Language) -> String {
    if task.is_plugin() {
        format!(
            "{} · {}",
            lang.text("插件包", "Plugin package"),
            task.file_name
        )
    } else {
        task.file_name.to_string()
    }
}

fn action(
    task: &Transfer,
    label: &'static str,
    command: Action,
    style: ButtonStyle,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ui = current(cx);
    ui.button(format!("{}-{label}", task.id), label, style)
        .aria_label(format!(
            "{label} · {}",
            title_for(task, crate::language::language(cx))
        ))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.focus_page(window, cx);
            this.host_command(move |host| host.transfer(command), cx)
        }))
}

impl Workspace {
    pub(super) fn transfer_card(&self, task: &Transfer, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let mut card = column()
            .flex_none()
            .gap(px(12.))
            .p(px(18.))
            .bg(rgb(ui.raised))
            .border_1()
            .border_color(rgb(ui.line))
            .rounded(px(12.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        ui.text(task.peer_name.to_string())
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate(),
                    )
                    .child(ui.caption(task.address.to_string()).flex_none())
                    .child(div().flex_1())
                    .child(badge(ui, task, lang)),
            )
            .child(ui.text(title_for(task, lang)).text_size(px(18.)))
            .child(ui.caption(crate::localized!(
                lang,
                "设备 ID · {}",
                "Device ID · {}",
                task.peer
            )));
        if task.status == Pending {
            card = card
                .child(ui.caption(format!(
                    "{} · {}",
                    bytes(task.total),
                    if task.is_plugin() {
                        lang.text("接收只保存安装包，稍后可单独审核安装", "Receiving saves the package for later review.")
                    } else {
                        lang.text("仅接收本次附件，超时自动拒绝", "Approval is for this file only. The request expires automatically.")
                    }
                )))
                .child(ui.caption(lang.text("请先向对方核实来源。当前连接未加密，文件将保存到本机收件箱。", "Verify the sender. This connection is unencrypted. Files go to the local inbox.")));
        } else {
            card = card.child(progress(ui, task));
        }
        if self.command_pending() {
            return card.child(ui.caption(lang.text("正在处理…", "Working…")));
        }
        let actions = row().gap(px(10.)).justify_end();
        match task.status {
            Pending => card.child(
                actions
                    .child(action(
                        task,
                        lang.text("拒绝", "Decline"),
                        Action::Decline(task.id),
                        ButtonStyle::Quiet,
                        cx,
                    ))
                    .child(action(
                        task,
                        if task.is_plugin() {
                            lang.text("接收插件包", "Receive package")
                        } else {
                            lang.text("接收附件", "Receive file")
                        },
                        Action::Accept(task.id),
                        ButtonStyle::Primary,
                        cx,
                    )),
            ),
            Receiving => card.child(actions.child(action(
                task,
                lang.text("取消接收", "Cancel transfer"),
                Action::Cancel(task.id),
                ButtonStyle::Quiet,
                cx,
            ))),
            _ => card,
        }
    }
}

pub(super) fn history(task: &Transfer, available: bool, cx: &mut Context<Workspace>) -> Div {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    let hint = match task.status {
        StorageFull => Some(lang.text(
            "本机未保存文件。请释放存储空间后让对方重发。",
            "File not saved. Free some storage, then ask the sender to resend.",
        )),
        WriteDenied => Some(lang.text(
            "本机未保存文件。请检查资料目录的写入权限后让对方重发。",
            "File not saved. Check profile write access before requesting another copy.",
        )),
        StorageFailed => Some(lang.text(
            "本机未保存文件。请检查收件箱目录是否可用后让对方重发。",
            "File not saved. Check the inbox directory before requesting another copy.",
        )),
        _ => None,
    };
    let at = task.started_at;
    let meta = format!(
        "{} · {} · {:02}:{:02}:{:02}",
        task.peer_name,
        bytes(task.total),
        at.hour(),
        at.minute(),
        at.second()
    );
    column()
        .flex_none()
        .gap(px(7.))
        .pb(px(14.))
        .border_b_1()
        .border_color(rgb(ui.line))
        .child(
            row()
                .gap(px(10.))
                .child(ui.text(title_for(task, lang)).truncate().flex_1())
                .child(badge(ui, task, lang)),
        )
        .child(ui.caption(meta).truncate())
        .when_some(hint, |card, message| card.child(ui.caption(message)))
        .when(
            task.is_plugin() && task.status == Received && available,
            |card| {
                let id = task.id;
                card.child(
                    row().child(
                        ui.button(
                            format!("review-{id}"),
                            lang.text("审核插件包", "Review plugin"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.navigate(Page::Plugins, window, cx);
                                this.plugin_command(
                                    synra_host::PluginAction::ReviewReceived(id),
                                    cx,
                                );
                            },
                        )),
                    ),
                )
            },
        )
        .when_some(task.saved_path.as_ref(), |card, path| {
            card.child(
                ui.caption(
                    path.to_string_lossy()
                        .replace('\\', "\\\u{200b}")
                        .replace('/', "/\u{200b}"),
                ),
            )
        })
}
