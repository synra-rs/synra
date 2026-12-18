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

fn badge(ui: &Palette, task: &Transfer) -> Div {
    let (label, tone) = match task.status {
        Pending => ("等待确认", Tone::Warning),
        Receiving if task.received == task.total && task.total > 0 => ("正在校验", Tone::Accent),
        Receiving => ("接收中", Tone::Accent),
        Cancelling => ("正在取消", Tone::Neutral),
        Received => ("已接收", Tone::Good),
        Declined => ("已拒绝", Tone::Neutral),
        Expired => ("已超时", Tone::Neutral),
        Cancelled => ("已取消", Tone::Neutral),
        Failed => ("接收失败", Tone::Warning),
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

fn action(
    task: &Transfer,
    label: &'static str,
    command: Action,
    style: ButtonStyle,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ui = current(cx);
    ui.button(format!("{}-{label}", task.id), label, style)
        .aria_label(format!("{label} · {}", task.file_name))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.focus_page(window, cx);
            this.host_command(move |host| host.transfer(command), cx)
        }))
}

impl Workspace {
    pub(super) fn transfer_card(&self, task: &Transfer, cx: &mut Context<Self>) -> Div {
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
                    .child(badge(ui, task)),
            )
            .child(ui.text(task.file_name.to_string()).text_size(px(18.)))
            .child(ui.caption(format!("设备 ID · {}", task.peer)));
        if task.status == Pending {
            card = card
                .child(ui.caption(format!(
                    "{} · {}",
                    bytes(task.total),
                    if task.is_plugin() {
                        "接收只保存安装包，稍后可单独审核安装"
                    } else {
                        "仅接收本次附件，超时自动拒绝"
                    }
                )))
                .child(ui.caption("请先向对方核实来源。当前连接未加密，文件将保存到本机收件箱。"));
        } else {
            card = card.child(progress(ui, task));
        }
        if self.command_pending() {
            return card.child(ui.caption("正在处理…"));
        }
        let actions = row().gap(px(10.)).justify_end();
        match task.status {
            Pending => card.child(
                actions
                    .child(action(
                        task,
                        "拒绝",
                        Action::Decline(task.id),
                        ButtonStyle::Quiet,
                        cx,
                    ))
                    .child(action(
                        task,
                        if task.is_plugin() {
                            "接收插件包"
                        } else {
                            "接收附件"
                        },
                        Action::Accept(task.id),
                        ButtonStyle::Primary,
                        cx,
                    )),
            ),
            Receiving => card.child(actions.child(action(
                task,
                "取消接收",
                Action::Cancel(task.id),
                ButtonStyle::Quiet,
                cx,
            ))),
            _ => card,
        }
    }
}

pub(super) fn history(task: &Transfer, available: bool, cx: &mut Context<Workspace>) -> Div {
    let ui = current(cx);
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
                .child(ui.text(task.file_name.to_string()).truncate().flex_1())
                .child(badge(ui, task)),
        )
        .child(ui.caption(meta).truncate())
        .when(
            task.is_plugin() && task.status == Received && available,
            |card| {
                let id = task.id;
                card.child(
                    row().child(
                        ui.button(format!("review-{id}"), "审核插件包", ButtonStyle::Quiet)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.navigate(Page::Plugins, window, cx);
                                this.plugin_command(
                                    synra_host::PluginAction::ReviewReceived(id),
                                    cx,
                                );
                            })),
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
