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
        let ui = current(cx);
        let cancel = ui
            .button("cancel-sync", "取消", ButtonStyle::Quiet)
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus_page(window, cx);
                this.cancel_sync(cx);
            }));
        let body = column()
            .gap(px(14.))
            .flex_1()
            .min_h_0()
            .child(title(ui, "同步插件"))
            .child(ui.text(key.id.to_string()));
        if self.plugins.surface.as_ref().is_some_and(|page| {
            page.key() != key
                || page.session().is_none()
                || page.suspended()
                || self.plugins.sync.is_none()
        }) || !snapshot
            .plugins
            .installed
            .iter()
            .any(|p| p.key == *key && p.active)
        {
            return body
                .child(ui.caption("插件状态已变化，请重新选择"))
                .child(cancel);
        }
        if let Some(plan) = &self.plugins.sync {
            let online = snapshot.nearby.contains(&plan.target())
                && snapshot
                    .devices
                    .iter()
                    .any(|d| d.device_id == plan.target() && d.paired && !d.blocked);
            let confirm = ui
                .button("confirm-sync", "确认发送", ButtonStyle::Primary)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.focus_page(window, cx);
                    this.confirm_sync(cx);
                }));
            return body
                .child(ui.caption(format!("版本 · {}", plan.version())))
                .child(
                    ui.text(format!("发送到 · {}", plan.device_name()))
                        .truncate(),
                )
                .child(ui.caption(format!("设备 ID · {}", plan.target())))
                .child(ui.caption("仅发送插件包。设置和授权留在本机，安装和启用由对方决定。"))
                .child(ui.status("连接未加密，请先与对方核实设备", Tone::Warning))
                .when(!online, |el| el.child(ui.caption("设备离线或配对已变化")))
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
                .child(ui.caption("正在检查对端安装状态…"))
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
            .gap(px(14.))
            .min_h_0()
            .overflow_y_scroll()
            .children(peers.map(|device| {
                let peer = device.device_id;
                let key = key.clone();
                let select = ui
                    .button(format!("select-sync-{peer}"), "检查", ButtonStyle::Quiet)
                    .aria_label(format!("检查 {} 上的安装状态", device.display_name))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_page(window, cx);
                        this.check_sync_target(key.clone(), peer, cx);
                    }));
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
                    .child(select)
            }));
        body.child(ui.caption(if empty {
            "暂无在线的已配对设备"
        } else {
            "选择一台已配对设备，先检查是否已安装"
        }))
        .child(choices)
        .child(row().justify_end().child(cancel))
    }
}
