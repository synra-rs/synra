//! GPUI owns the choice and confirmation. Core owns the peer and package binding.
use super::{Context, PluginKey, Source, Workspace};
use synra_host::DeviceId;

impl Workspace {
    pub(crate) fn check_sync_target(
        &mut self,
        key: PluginKey,
        peer: DeviceId,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.plugins.busy() || self.plugins.choosing.as_ref() != Some(&key) {
            return;
        }
        self.plugins.sync = None;
        self.plugins.error = None;
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| anyhow::anyhow!("宿主尚未启动"))?;
            host.plan_sync_to(key, peer)
        });
        // Leaving the picker drops this task and its result, even if a dial finishes late.
        self.plugins.planning = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.planning = None;
                match result {
                    Ok(plan) => this.plugins.sync = Some(plan),
                    Err(error) => this.plugins.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn confirm_sync(&mut self, cx: &mut Context<Self>) {
        if self.plugins.busy() {
            return;
        }
        let Some(plan) = self.plugins.sync.take() else {
            return;
        };
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugins.notice = Some("正在发送插件包，等待对方确认接收…".into());
        let job = cx
            .background_executor()
            .spawn(async move { plan.confirm() });
        self.plugins.command = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.command = None;
                this.plugins.notice = None;
                match result {
                    Ok(()) => {
                        this.plugins.notice =
                            Some("插件包已送达。对方可在接收记录中审核安装。".into())
                    }
                    Err(error) => this.plugins.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
