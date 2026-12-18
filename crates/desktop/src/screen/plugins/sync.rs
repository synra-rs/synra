//! Trusted host controls. The confirmation target is immutable.
use super::*;
use synra_host::{PluginKey, Snapshot};

impl Workspace {
    pub(super) fn sync_panel(
        &self,
        snapshot: &Snapshot,
        key: &PluginKey,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let expected = self.plugins.sync.as_ref().map(|review| review.id);
        let plugin = key.clone();
        let cancel = ui
            .button(
                "cancel-sync",
                lang.text("取消", "Cancel"),
                ButtonStyle::Quiet,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.plugins.choosing.as_ref() != Some(&plugin)
                    || this.plugins.sync.as_ref().map(|review| review.id) != expected
                {
                    return;
                }
                this.focus_page(window, cx);
                this.cancel_sync(cx);
            }));
        let body = column()
            .gap(px(14.))
            .flex_1()
            .min_h_0()
            .child(title(ui, lang.text("同步插件", "Sync plugin")))
            .child(ui.text(key.id.to_string()));
        if self.plugins.surface.as_ref().is_some_and(|page| {
            page.key() != key
                || page.session().is_none()
                || page.suspended()
                || self.plugins.sync.is_none()
        }) || !self.sync_source_active(key)
        {
            return body
                .child(ui.caption(lang.text(
                    "插件状态已变化，请重新选择",
                    "Plugin status changed. Select it again.",
                )))
                .child(cancel);
        }
        if snapshot.devices_unavailable() {
            return body
                .child(ui.caption(lang.text(
                    "暂时无法读取设备，请在设备页重试。",
                    "Devices unavailable. Retry on the Devices page.",
                )))
                .child(cancel);
        }
        if let Some(review) = &self.plugins.sync {
            let id = review.id;
            let plan = &review.value;
            let online = self.accepts_plan(plan);
            let confirm = ui
                .button(
                    "confirm-sync",
                    lang.text("确认发送", "Send"),
                    ButtonStyle::Primary,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.confirm_sync(id, window, cx);
                }));
            return body
                .child(ui.caption(crate::localized!(lang, "版本 · {}", "Version · {}", plan.version())))
                .child(
                    ui.text(crate::localized!(lang, "发送到 · {}", "Send to · {}", plan.device_name()))
                        .truncate(),
                )
                .child(ui.caption(crate::localized!(lang, "设备 ID · {}", "Device ID · {}", plan.target())))
                .child(ui.caption(lang.text("仅发送插件包。设置和授权留在本机，安装和启用由对方决定。", "Only the package is sent. Settings and permissions stay here. The recipient decides whether to install and enable it.")))
                .child(ui.status(lang.text("连接未加密，请先与对方核实设备", "Unencrypted connection. Verify the other device first."), Tone::Warning))
                .when(!online, |el| el.child(ui.caption(lang.text("设备离线或配对已变化", "Offline or no longer paired"))))
                .child(
                    row()
                        .gap(px(8.))
                        .justify_end()
                        .child(cancel)
                        .when(online, |el| el.child(confirm)),
                );
        }
        if self.plugins.busy() {
            return body
                .child(ui.caption(lang.text(
                    "正在检查对端安装状态…",
                    "Checking installation on the other device…",
                )))
                .child(cancel);
        }
        let mut peers = snapshot
            .devices
            .iter()
            .filter(|d| d.paired && !d.blocked && snapshot.nearby.contains(&d.device_id))
            .peekable();
        let empty = peers.peek().is_none();
        let choices = column()
            .id("sync-targets")
            .track_scroll(&self.plugins.scroll)
            .gap(px(14.))
            .min_h_0()
            .overflow_y_scroll()
            .children(peers.map(|device| {
                let peer = device.device_id;
                let key = key.clone();
                let select = ui
                    .button(
                        format!("select-sync-{peer}"),
                        lang.text("检查", "Check"),
                        ButtonStyle::Quiet,
                    )
                    .aria_label(crate::localized!(
                        lang,
                        "检查 {} 上的安装状态",
                        "Check installation on {}",
                        device.display_name
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_page(window, cx);
                        this.check_sync_target(key.clone(), peer, cx);
                    }));
                focus_row(
                    &self.plugins.scroll,
                    format!("sync-row-{peer}"),
                    row()
                        .gap(px(12.))
                        .flex_none()
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(px(4.))
                                .child(ui.text(device.display_name.clone()).truncate())
                                .child(ui.caption(peer.to_string())),
                        )
                        .child(select),
                )
            }));
        body.child(ui.caption(if empty {
            lang.text("暂无在线的已配对设备", "No paired devices online")
        } else {
            lang.text(
                "选择一台已配对设备，先检查是否已安装",
                "Choose a paired device to check its installation status.",
            )
        }))
        .child(choices)
        .child(row().justify_end().child(cancel))
    }
}
