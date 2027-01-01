use super::*;

pub(in crate::screen) fn history(task: &Transfer, cx: &mut Context<Workspace>) -> Div {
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
