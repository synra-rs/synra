//! A UI decision is valid for the source and recipient the user saw.
//! Never resurrect it when a peer reappears. The host independently checks
//! the pairing generation, route and grants before performing the operation.
use super::{Context, PluginKey, Workspace};
use synra_host::{DeviceId, FileChoice, Language, PluginCard, PluginSyncPlan, SendIssue};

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
        let issue = match self.live.snapshot.as_ref() {
            None => SendIssue::Unavailable,
            Some(snapshot) => self
                .plugins
                .file
                .as_ref()
                .and_then(|review| review.value.issue(snapshot))
                .or_else(|| {
                    self.plugins
                        .sync
                        .as_ref()
                        .and_then(|review| review.value.issue(snapshot))
                })
                .or_else(|| {
                    self.plugins
                        .planning
                        .as_ref()
                        .and_then(|(id, _)| snapshot.recipient(*id).err())
                })
                .unwrap_or(SendIssue::SourceChanged),
        };
        self.plugins.file = None;
        self.plugins.clear_sync();
        self.plugins.notice = Some(send_error(crate::language::language(cx), issue).into());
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

fn send_error(lang: Language, issue: SendIssue) -> &'static str {
    match issue {
        SendIssue::Unavailable => lang.text(
            "暂时无法读取设备，请在设备页重试。",
            "Device list unavailable. Retry in Devices.",
        ),
        SendIssue::Offline => lang.text(
            "设备离线或配对已变化，请重新选择设备。",
            "Device offline or pairing changed. Choose a device again.",
        ),
        SendIssue::Renamed => lang.text(
            "设备名称已变化，请重新核对。",
            "Device renamed. Check the recipient again.",
        ),
        SendIssue::SourceChanged => lang.text(
            "插件或设备状态已变化，请重新检查后再发送。",
            "Plugin or device changed. Check again before sending.",
        ),
        SendIssue::Expired => lang.text(
            "发送确认已过期，请重新发起。",
            "Confirmation expired. Start a new transfer.",
        ),
    }
}

#[test]
fn send_problems_have_distinct_recovery_messages() {
    use SendIssue::*;
    for lang in [Language::Chinese, Language::English] {
        let messages = [Unavailable, Offline, Renamed, SourceChanged, Expired]
            .map(|issue| send_error(lang, issue));
        assert!(messages.iter().all(|s| !s.is_empty()));
        assert_eq!(
            messages
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            5
        );
    }
}
