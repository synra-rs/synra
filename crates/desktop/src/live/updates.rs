//! Each host subscription belongs to one epoch and carries full replacements.
use super::*;

use synra_host::Subscription;

#[cfg(all(test, feature = "smoke"))]
mod tests;

pub(super) async fn receive(updates: Subscription, mut apply: impl FnMut(Arc<Snapshot>) -> bool) {
    while let Ok(snapshot) = updates.recv().await {
        if !apply(snapshot) {
            break;
        }
        // One complete snapshot per turn. Even a producer that refills the
        // slot synchronously cannot monopolize the foreground executor.
        // yield_now schedules the last pending update without another send.
        futures_lite::future::yield_now().await;
    }
}

impl Workspace {
    #[cfg(windows)]
    pub(crate) fn set_host_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if visible != self.live.hidden {
            return;
        }
        self.live.hidden = !visible;
        self.show_diagnostics(visible, cx);
        if visible {
            cx.notify();
        } else {
            self.live.approval.clear();
            self.live.inbox = None;
            self.stop_remote_pointer(cx);
        }
    }

    pub(super) fn apply_snapshot(&mut self, snapshot: Arc<Snapshot>, cx: &mut Context<Self>) {
        if let Some(old) = &self.live.snapshot
            && (snapshot.epoch != old.epoch || snapshot.revision <= old.revision)
        {
            return;
        }
        if self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|old| snapshot.only_progress_since(old))
        {
            self.live.snapshot = Some(snapshot);
            if !self.live.hidden && self.page == crate::workspace::Page::Home {
                cx.notify();
            }
            return;
        }
        if snapshot.plugins.ready
            && self.live.snapshot.as_ref().is_none_or(|s| !s.plugins.ready)
            && !self.live.recovery.plugins_paused()
            && let Source::Live(_, slot) = &self.source
            && slot.get().is_some()
        {
            slot.schedule_updates(cx.background_executor());
        }
        #[cfg(windows)]
        self.follow_receipts(&snapshot, cx);
        #[cfg(windows)]
        if let Some(controls) = &self.controls
            && new_prompt(self.live.snapshot.as_deref(), &snapshot)
        {
            controls.signals.prompt();
        }
        if !snapshot.pointer.as_ref().is_some_and(|p| {
            p.phase == synra_host::PointerPhase::Pending
                && Some(p.session) == self.live.pointer_review
        }) {
            self.live.pointer_review = None;
        }
        if snapshot.transfers.iter().any(|t| t.status.active()) {
            self.live.inbox = None;
        }
        self.live.approval.reconcile(&snapshot, cx);
        self.follow_devices(&snapshot);
        if self.settings.publishers.is_none()
            && matches!(self.plugins.confirm, Some(synra_host::PluginAction::Publisher(request, ..))
                if request != snapshot.plugins.publisher_request)
        {
            self.plugins.confirm = None;
        }
        if self
            .live
            .snapshot
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(&old.plugins, &snapshot.plugins))
        {
            self.follow_installed(&snapshot.plugins);
            self.follow_package_review(&snapshot.plugins, cx);
        }
        self.follow_sources(&snapshot, cx);
        self.follow_profile(&snapshot, cx);
        let refresh = self.live.snapshot.as_ref().is_none_or(|old| {
            !Arc::ptr_eq(&old.devices, &snapshot.devices)
                || !Arc::ptr_eq(&old.plugins, &snapshot.plugins)
        });
        if refresh
            || self.live.snapshot.as_ref().is_some_and(|old| {
                !Arc::ptr_eq(&old.nearby, &snapshot.nearby) || old.notice != snapshot.notice
            })
        {
            self.home_model
                .refresh(&snapshot, self.live.recovery.plugins_paused());
        }
        self.live.snapshot = Some(snapshot);
        self.reconcile_reviews(cx);
        if refresh {
            self.refresh_palette(cx);
        }
        cx.notify();
    }
}

#[cfg(windows)]
fn new_prompt(previous: Option<&Snapshot>, next: &Snapshot) -> bool {
    use synra_host::{Pairing, TransferState};
    if let Some(Pairing::Incoming(ask)) = &next.pairing
        && previous
            .and_then(|s| s.pairing.as_ref())
            .is_none_or(|p| p.id() != ask.id)
    {
        return true;
    }
    if let Some(prompt) = &next.approval
        && previous
            .and_then(|s| s.approval.as_ref())
            .is_none_or(|old| old.id != prompt.id)
    {
        return true;
    }
    if let Some(request) = &next.pointer
        && request.phase == synra_host::PointerPhase::Pending
        && previous
            .and_then(|s| s.pointer.as_ref())
            .is_none_or(|p| p.session != request.session)
    {
        return true;
    }
    next.transfers.iter().any(|row| {
        row.status == TransferState::Pending
            && previous.is_none_or(|s| !s.transfers.iter().any(|old| old.id == row.id))
    })
}
