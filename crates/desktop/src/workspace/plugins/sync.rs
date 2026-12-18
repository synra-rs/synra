//! GPUI owns the choice and confirmation. Core owns the peer and package binding.
use super::{Confirmation, Context, PluginKey, Source, Window, Workspace};
use synra_host::{DeviceId, PluginSyncPlan, RequestId};

impl Workspace {
    pub(crate) fn choose_sync(
        &mut self,
        key: PluginKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plugins.busy() || self.active_detail(&key).is_none() {
            return;
        }
        self.focus_page(window, cx);
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugins.choosing = Some(key);
        cx.notify();
    }

    pub(super) fn review_sync(&mut self, plan: PluginSyncPlan, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        let remaining = plan.remaining();
        if !self.accepts_plan(&plan) {
            drop(plan);
            self.discard_review(cx);
            return;
        }
        self.plugins.notice = None;
        self.plugins.choosing = Some(plan.key().clone());
        self.plugins.sync = Some(Confirmation::new(
            plan,
            remaining,
            cx,
            move |this, id, cx| {
                if Confirmation::claim(&mut this.plugins.sync, id).is_none() {
                    return;
                }
                this.cancel_sync(cx);
                this.plugins.notice = Some(
                    lang.text(
                        "同步确认已过期，请重新检查设备。",
                        "Sync confirmation expired. Check the device again.",
                    )
                    .into(),
                );
            },
        ));
    }

    pub(crate) fn cancel_sync(&mut self, cx: &mut Context<Self>) {
        self.plugins.clear_sync();
        self.plugins.error = None;
        if self.plugins.surface.is_some() {
            self.refresh_surface(cx);
        }
        cx.notify();
    }

    pub(crate) fn check_sync_target(
        &mut self,
        key: PluginKey,
        peer: DeviceId,
        cx: &mut Context<Self>,
    ) {
        let lang = crate::language::language(cx);
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.plugins.busy()
            || !self.sync_source_active(&key)
            || self.send_target(peer).is_none()
            || self.plugins.choosing.as_ref() != Some(&key)
            || self.plugins.surface.is_some()
            || self.plugins.sync.is_some()
        {
            return;
        }
        self.plugins.error = None;
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| {
                anyhow::anyhow!(lang.text("宿主尚未启动", "Host has not started"))
            })?;
            host.plan_sync_to(key, peer)
        });
        // Leaving the picker drops this task and its result, even if a dial finishes late.
        self.plugins.planning = Some((
            peer,
            cx.spawn(async move |weak, cx| {
                let result = job.await;
                let _ = weak.update(cx, |this, cx| {
                    this.plugins.planning = None;
                    match result {
                        Ok(plan) => this.review_sync(plan, cx),
                        Err(error) => this.plugins.error = Some(format!("{error:#}")),
                    }
                    cx.notify();
                });
            }),
        ));
        cx.notify();
    }

    pub(crate) fn confirm_sync(
        &mut self,
        id: RequestId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lang = crate::language::language(cx);
        if self.plugins.busy()
            || self
                .plugins
                .sync
                .as_ref()
                .is_none_or(|review| review.id != id || !self.accepts_plan(&review.value))
        {
            return;
        }
        let Some(plan) = Confirmation::claim(&mut self.plugins.sync, id) else {
            return;
        };
        self.focus_page(window, cx);
        self.plugins.clear_sync();
        self.plugins.error = None;
        self.plugins.notice = Some(
            lang.text(
                "正在发送插件包，等待对方确认接收…",
                "Sending package. Waiting for the recipient to accept…",
            )
            .into(),
        );
        let job = cx
            .background_executor()
            .spawn(async move { plan.confirm() });
        self.plugins.command = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.command = None;
                this.plugins.notice = None;
                if this
                    .plugins
                    .surface
                    .as_ref()
                    .is_some_and(|page| !page.suspended())
                {
                    this.refresh_surface(cx);
                }
                match result {
                    Ok(()) => this.plugins.notice = Some(
                        lang.text(
                            "插件包已送达。对方可在接收记录中审核安装。",
                            "Delivered. The recipient can review the package in transfer history.",
                        )
                        .into(),
                    ),
                    Err(error) => this.plugins.error = Some(error.message(lang).into()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
