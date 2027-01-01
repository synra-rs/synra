use gpui::relative;
use synra_host::{Transfer, TransferAction as Action, TransferState::*};

use super::*;

pub(super) fn bytes(value: u64) -> String {
    match value {
        0..1024 => format!("{value} B"),
        1024..1048576 => format!("{:.1} KiB", value as f64 / 1024.),
        _ => format!("{:.1} MiB", value as f64 / 1048576.),
    }
}

pub(super) fn badge(ui: &Palette, task: &Transfer, lang: synra_host::Language) -> Div {
    let (label, tone) = match task.status {
        Reviewing => (lang.text("待授权", "Review"), Tone::Warning),
        InvalidPackage => (lang.text("校验失败", "Invalid package"), Tone::Warning),
        InstallFailed => (lang.text("安装失败", "Install failed"), Tone::Warning),
        RequestFailed(_) => (lang.text("获取失败", "Request failed"), Tone::Warning),
        Requesting => (lang.text("等待响应", "Waiting for reply"), Tone::Accent),
        Receiving if task.review.is_some() => (lang.text("正在安装", "Installing"), Tone::Accent),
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

pub(super) fn progress(ui: &Palette, task: &Transfer) -> Div {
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

pub(super) fn action(
    task: &Transfer,
    label: &'static str,
    command: Action,
    style: ButtonStyle,
    cx: &mut Context<Workspace>,
) -> synra_ui::Button {
    let ui = current(cx);
    ui.button(format!("{}-{label}", task.id), label, style)
        .aria_label(format!(
            "{label} · {}",
            title_for(task, crate::language::language(cx))
        ))
        .on_click(cx.listener(move |this, _, window, cx| {
            if this.live.incoming.is_none() {
                this.focus_page(window, cx);
            }
            this.host_command(move |host| host.transfer(command), cx)
        }))
}

impl Workspace {
    pub(super) fn transfer_card(
        &self,
        task: &Transfer,
        modal: bool,
        cx: &mut Context<Self>,
    ) -> Div {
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
        if let Some(recipient) = task.recipient() {
            card = card.child(ui.caption(crate::localized!(
                lang,
                "接收插件 · {recipient}",
                "Receiving plugin · {recipient}"
            )));
        }
        if task.status.awaiting() {
            let seconds = task
                .deadline
                .saturating_duration_since(std::time::Instant::now())
                .as_secs();
            card = card
                .child(ui.caption(format!(
                    "{} · {}",
                    bytes(task.total),
                    crate::localized!(lang, "剩余 {seconds} 秒", "{seconds} seconds left")
                )))
                .child(ui.caption(if task.is_plugin() {
                    lang.text("插件包连接未加密，请先核对设备和来源。","Plugin sync is unencrypted. Check the device and source.")
                } else {
                    lang.text("文件通过配对验证的加密连接接收。请核对文件和接收插件。","Files use an encrypted connection verified during pairing. Check the file and receiving plugin.")
                }));
            if let Some(review) = &task.review {
                card = card
                    .child(ui.text(format!(
                        "{} · {}",
                        lang.text("声明的发布者", "Declared publisher"),
                        review.publisher
                    )))
                    .child(
                        ui.caption(match &review.fingerprint {
                            Some(key) => {
                                format!("{} · {key}", lang.text("签名已校验", "Signature verified"))
                            }
                            None => lang
                                .text(
                                    "未签名，无法验证发布者身份",
                                    "Unsigned, publisher unverified",
                                )
                                .into(),
                        }),
                    )
                    .child(ui.text(lang.text(
                        "安装并启用后将授予以下权限",
                        "Permissions granted on installation",
                    )))
                    .children(review.grants.iter().map(|g| ui.caption(g.clone())));
                if review.grants.is_empty() {
                    card = card.child(ui.caption(lang.text("无需授权", "None")));
                }
            } else if task.is_plugin() {
                card = card.child(ui.text(lang.text(
                    "接收并校验插件包后，请核对发布者和权限再决定是否安装。",
                    "Check the publisher and permissions after download before installing.",
                )));
            }
        } else if task.status != Requesting {
            card = card.child(progress(ui, task));
        }
        if self.command_pending() {
            return card.child(ui.caption(lang.text("正在处理…", "Working…")));
        }
        if task.status.awaiting() {
            let choices = [
                (
                    lang.text("拒绝", "Decline"),
                    Action::Decline(task.id),
                    ButtonStyle::Quiet,
                ),
                (
                    if task.status == Reviewing {
                        lang.text("接收并启用", "Receive and enable")
                    } else if task.is_plugin() {
                        lang.text("接收并审核", "Receive and review")
                    } else {
                        lang.text("接收", "Accept")
                    },
                    task.acceptance(),
                    ButtonStyle::Primary,
                ),
                (
                    lang.text("稍后处理", "Later"),
                    Action::Later(task.id),
                    ButtonStyle::Quiet,
                ),
            ];
            let mut bar = row().gap(px(8.)).justify_end().flex_wrap();
            for i in [2, 0, 1] {
                if !modal && i == 2 {
                    continue;
                }
                let (label, command, style) = choices[i];
                let mut button = action(task, label, command, style, cx);
                if modal && let Some(dialog) = &self.live.incoming {
                    button = button.track_focus(&dialog.buttons[i]);
                }
                bar = bar.child(button);
            }
            card = card.child(bar);
        } else if matches!(task.status, Requesting | Receiving) && task.review.is_none() {
            card = card.child(action(
                task,
                lang.text("取消接收", "Cancel transfer"),
                Action::Cancel(task.id),
                ButtonStyle::Quiet,
                cx,
            ));
        }
        card
    }
}

pub(super) fn history(task: &Transfer, cx: &mut Context<Workspace>) -> Div {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    let hint = match task.status {
        InvalidPackage => Some(lang.text(
            "请核对版本、签名及必需权限。",
            "Check version, signature and required permissions.",
        )),
        InstallFailed => Some(lang.text(
            "请在插件页核对安装状态及权限。",
            "Check installation and permissions in Plugins.",
        )),
        StorageFull => Some(lang.text(
            "本机未保存文件。请释放存储空间后让对方重发。",
            "File not saved. Free some storage, then ask the sender to resend.",
        )),
        WriteDenied => Some(lang.text(
            "本机未保存文件。请检查资料目录的写入权限后让对方重发。",
            "File not saved. Check profile write access before requesting another copy.",
        )),
        StorageFailed => Some(lang.text(
            "本机未保存文件。请检查资料目录是否可用后让对方重发。",
            "File not saved. Check the profile directory before requesting another copy.",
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
        .when(task.is_plugin() && task.status == Received, |card| {
            card.child(
                ui.caption(lang.text("同步时已安装并启用", "Installed and enabled during sync")),
            )
        })
}
