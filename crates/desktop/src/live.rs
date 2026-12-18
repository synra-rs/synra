mod host_slot;

use gpui::{Context, Task, px};
use std::sync::Arc;
use synra_host::{DeviceCard, Snapshot};

use crate::{Source, workspace::Workspace};

pub(super) use host_slot::HostSlot;

#[derive(Default)]
pub(super) struct Live {
    pub snapshot: Option<Arc<Snapshot>>,
    pub starting: bool,
    restore_selection: Option<(synra_host::RequestId, synra_host::DeviceId)>,
    pub recovery: synra_host::Recovery,
    pub acknowledging: Option<Task<()>>,
    pub ack_failed: bool,
    pub confirm: Option<crate::workspace::device::DeviceDialog>,
    pub pointer_review: Option<synra_host::SessionId>,
    subscription: Option<Task<()>>,
    command: Option<Task<()>>,
}

impl Workspace {
    pub(super) fn command_pending(&self) -> bool {
        self.live.command.is_some()
    }

    pub(super) fn refresh_live(&mut self, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.live.starting {
            return;
        }
        if self.live.subscription.is_some() && slot.get().is_some() {
            let lang = crate::language::language(cx);
            self.host_command(
                move |host| {
                    host.scan().map_err(|_| {
                        anyhow::anyhow!(
                            "{}",
                            lang.text(
                                "扫描未启动，请重试。",
                                "Could not start the scan. Try again."
                            )
                        )
                    })
                },
                cx,
            );
            return;
        }
        self.live.starting = true;
        self.error = None;
        let slot = slot.clone();
        let mut startup = cx.global::<crate::language::Startup>().0;
        startup.system_dark = self.theme.system_dark;
        let worker = cx
            .background_executor()
            .spawn(async move { slot.start(startup) });
        self.live.subscription = Some(cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let updates = weak.update(cx, |this, cx| {
                this.live.starting = false;
                cx.notify();
                match result {
                    Ok((updates, recovery)) => {
                        this.live.recovery = recovery;
                        this.refresh_language(cx);
                        this.refresh_theme(cx);
                        Some(updates)
                    }
                    Err(error) => {
                        this.error = Some(format!("{error:#}"));
                        None
                    }
                }
            });
            let Ok(Some(updates)) = updates else { return };
            while let Ok(snapshot) = updates.recv().await {
                if weak
                    .update(cx, |this, cx| {
                        if let Some(old) = &this.live.snapshot
                            && snapshot.epoch == old.epoch && snapshot.revision <= old.revision {
                            return;
                        }
                        if this.live.snapshot.as_ref().is_some_and(|old| snapshot.only_progress_since(old)) {
                            this.live.snapshot = Some(snapshot);
                            if this.page == crate::workspace::Page::Home {
                                cx.notify();
                            }
                            return;
                        }
                        #[cfg(windows)]
                        this.follow_receipts(&snapshot, cx);
                        #[cfg(windows)]
                        if let Some(controls) = &this.controls
                            && new_prompt(this.live.snapshot.as_deref(), &snapshot)
                        {
                            controls.signals.prompt();
                        }
                        if !snapshot.pointer.as_ref().is_some_and(|p| {
                            p.phase == synra_host::PointerPhase::Pending
                                && Some(p.session) == this.live.pointer_review
                        }) {
                            this.live.pointer_review = None;
                        }
                        this.follow_devices(&snapshot);
                        if let Some(page) = &this.plugins.surface
                            && (page.session().is_none()
                                || !snapshot
                                    .plugins
                                    .installed
                                    .iter()
                                    .any(|card| card.active && &card.key == page.key()))
                        {
                            this.plugins.clear_draft();
                        }
                        if this.settings.publishers.is_none()
                            && matches!(this.plugins.confirm, Some(synra_host::PluginAction::Publisher(request, ..))
                                if request != snapshot.plugins.publisher_request)
                        {
                            this.plugins.confirm = None;
                        }
                        if this.live.snapshot.as_ref().is_none_or(|old| !Arc::ptr_eq(&old.plugins, &snapshot.plugins)) {
                            this.follow_installed(&snapshot.plugins);
                        }
                        this.follow_sources(&snapshot, cx);
                        this.follow_profile(&snapshot, cx);
                        let refresh = this.live.snapshot.as_ref().is_none_or(|old| {
                            !Arc::ptr_eq(&old.devices, &snapshot.devices)
                                || !Arc::ptr_eq(&old.plugins, &snapshot.plugins)
                        });
                        if refresh || this.live.snapshot.as_ref().is_some_and(|old| {
                            !Arc::ptr_eq(&old.nearby, &snapshot.nearby)
                                || old.notice != snapshot.notice
                        }) {
                            this.home_model.refresh(&snapshot, this.live.recovery.plugins_paused());
                        }
                        this.live.snapshot = Some(snapshot);
                        if refresh { this.refresh_palette(cx); }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn host_command(
        &mut self,
        action: impl FnOnce(&synra_host::Host) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.live.command.is_some() {
            return;
        }
        self.error = None;
        let slot = slot.clone();
        let worker = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| anyhow::anyhow!("宿主尚未启动"))?;
            action(host)
        });
        self.live.command = Some(cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.command = None;
                this.error = result.err().map(|error| format!("{error:#}"));
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn follow_devices(&mut self, snapshot: &Snapshot) {
        if snapshot.devices_unavailable() {
            self.live.confirm = None;
            if let Some(selected) = self.devices.current()
                && self
                    .live
                    .snapshot
                    .as_ref()
                    .is_some_and(|old| old.epoch == snapshot.epoch)
            {
                self.live.restore_selection = Some((snapshot.epoch, selected.device_id));
            }
        }
        self.replace_devices(snapshot.devices.clone(), snapshot.nearby.clone());
        if !snapshot.devices_unavailable()
            && let Some((epoch, id)) = self.live.restore_selection.take()
            && epoch == snapshot.epoch
        {
            self.devices.select(id);
            self.show_selection();
        }
    }

    pub(super) fn replace_devices(
        &mut self,
        rows: Arc<[DeviceCard]>,
        nearby: Arc<std::collections::HashSet<synra_host::DeviceId>>,
    ) {
        if self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.devices, &rows) && Arc::ptr_eq(&s.nearby, &nearby))
        {
            return;
        }
        let handle = self.scroll.0.borrow().base_handle.clone();
        let mut offset = handle.offset();
        let old_top = (-f32::from(offset.y) / crate::screen::ROW_HEIGHT).max(0.) as usize;
        // If the reader's first row disappears, prefer its old successor,
        // then its predecessor. Never use a reading anchor as a selection.
        let anchors = [Some(old_top), Some(old_top + 1), old_top.checked_sub(1)]
            .map(|index| self.devices.at(index?).map(|card| card.device_id));
        if !self.devices.update(rows, nearby) {
            return;
        }
        if let Some(index) = anchors
            .into_iter()
            .flatten()
            .find_map(|id| self.devices.index_of(id))
            && index != old_top
        {
            offset.y += px((old_top as f32 - index as f32) * crate::screen::ROW_HEIGHT);
            handle.set_offset(offset);
        }
        // GPUI applies keyboard navigation in prepaint. A refresh can arrive
        // between the key and that draw, invalidating the queued row index.
        let mut scroll = self.scroll.0.borrow_mut();
        if let Some(mut deferred) = scroll.deferred_scroll_to_item.take()
            && let Some(index) = self.devices.position()
        {
            deferred.item_index = index;
            scroll.deferred_scroll_to_item = Some(deferred);
        }
        self.copied = None;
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
