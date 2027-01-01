//! A UI decision is valid for the source and recipient the user saw.
//! Never resurrect it when a peer reappears. The host independently checks
//! the pairing generation, route and grants before performing the operation.
use super::{Context, PluginKey, Workspace};
use synra_host::{DeviceId, FileChoice, PluginCard, PluginSyncPlan};

impl Workspace {
    /// Both detail buttons can receive a click after the selection changed.
    pub(super) fn active_detail(&self, key: &PluginKey) -> Option<&PluginCard> {
        if self.page != crate::workspace::Page::Plugins
            || self.palette.is_some()
            || self.live.recovery.plugins_paused()
            || self.plugins.discovering()
            || self.guest.is_some()
            || self.plugins.confirm.is_some()
            || self.plugins.draft.is_some()
            || self.plugins.inspection.is_some()
            || self.plugins.choosing.is_some()
            || self.plugins.sync.is_some()
        {
            return None;
        }
        self.active_source(key)
    }

    pub(super) fn send_target(&self, peer: DeviceId) -> Option<&str> {
        self.live.snapshot.as_ref()?.recipient(peer).ok()
    }

    fn active_source(&self, key: &PluginKey) -> Option<&PluginCard> {
        if self.guest.is_some() {
            let (_, card, _) = self.guest_binding()?;
            return (card.key == *key).then_some(card);
        }
        let library = &self.live.snapshot.as_ref()?.plugins;
        self.installed.index.current(library).filter(|card| {
            library.ready && library.review.is_none() && card.active && card.key == *key
        })
    }

    pub(crate) fn sync_source_active(&self, key: &PluginKey) -> bool {
        self.active_source(key).is_some()
    }

    pub(crate) fn accepts_plan(&self, plan: &PluginSyncPlan) -> bool {
        self.active_source(plan.key()).is_some()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| plan.issue(s).is_none())
    }

    pub(crate) fn accepts_file(&self, file: &FileChoice) -> bool {
        self.guest_binding().is_some()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| file.issue(s).is_none())
    }

    pub(crate) fn reconcile_reviews(&mut self, cx: &mut Context<Self>) {
        let panel = &self.plugins;
        let invalid = if let Some(file) = &panel.file {
            !self.accepts_file(&file.value)
        } else if let Some(review) = &panel.sync {
            !self.accepts_plan(&review.value)
        } else if let Some(key) = &panel.choosing {
            !self.sync_source_active(key)
                || panel
                    .planning
                    .as_ref()
                    .is_some_and(|(peer, _)| self.send_target(*peer).is_none())
        } else {
            false
        };
        if invalid {
            self.discard_review(cx);
        }
    }

    pub(super) fn discard_review(&mut self, cx: &mut Context<Self>) {
        self.plugins.file = None;
        self.plugins.clear_sync();
        self.plugins.notice = Some(
            crate::language::language(cx)
                .text(
                    "插件或设备状态已变化，请重新检查后再发送。",
                    "Plugin or device changed. Check again before sending.",
                )
                .into(),
        );
        if let Some(guest) = &self.guest {
            if guest.active {
                self.refresh_surface(cx);
            } else {
                self.suspend_surface(cx);
            }
        }
        cx.notify();
    }
}
