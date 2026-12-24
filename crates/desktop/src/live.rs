mod approval;
mod command;
mod host_slot;
pub(crate) mod inbox;
#[cfg(all(test, feature = "smoke"))]
mod settings_tests;
#[cfg(all(test, feature = "smoke"))]
mod surface_tests;
#[cfg(all(test, feature = "smoke"))]
pub(crate) mod test_session;
mod updates;

use gpui::{Context, Task, px};
use std::sync::Arc;
use synra_host::{DeviceCard, Snapshot};

use crate::{Source, workspace::Workspace};

pub(super) use host_slot::HostSlot;

#[derive(Default)]
pub(super) struct Live {
    pub snapshot: Option<Arc<Snapshot>>,
    pub starting: bool,
    hidden: bool,
    restore_selection: Option<(synra_host::RequestId, synra_host::DeviceId)>,
    pub recovery: synra_host::Recovery,
    pub acknowledging: Option<Task<()>>,
    pub ack_failed: bool,
    pub confirm: Option<crate::workspace::device::DeviceDialog>,
    pub approval: approval::Review,
    pub inbox: Option<inbox::Inbox>,
    pub incoming: Option<crate::screen::Incoming>,
    pub tick: Option<Task<()>>,
    subscription: Option<Task<()>>,
    command: Option<Task<()>>,
}

impl Workspace {
    pub(crate) fn listen_guest(
        &mut self,
        updates: synra_host::Subscription,
        cx: &mut Context<Self>,
    ) {
        self.live.subscription = Some(cx.spawn(async move |weak, cx| {
            updates::receive(updates, |snapshot| {
                weak.update(cx, |view, cx| view.guest_snapshot(snapshot, cx))
                    .unwrap_or(false)
            })
            .await;
            let _ = weak.update(cx, |view, cx| view.retire_guest(cx));
        }));
    }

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
            self.scan_devices(cx);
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
            updates::receive(updates, |snapshot| {
                weak.update(cx, |view, cx| view.apply_snapshot(snapshot, cx))
                    .is_ok()
            })
            .await;
        }));
        cx.notify();
    }

    pub(crate) fn scan_devices(&mut self, cx: &mut Context<Self>) {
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
    }

    fn follow_devices(&mut self, snapshot: &Snapshot) {
        if snapshot.devices_unavailable() {
            // Keep the dialog's focus handles until the next render can
            // move focus. A successful retry must not rearm the old decision.
            if let Some(dialog) = &mut self.live.confirm {
                dialog.invalidated = true;
            }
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
