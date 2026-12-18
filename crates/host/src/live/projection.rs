use std::{collections::HashSet, sync::Arc};

use anyhow::Result;
use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use synra_store::sqlite::now_ms;

use super::{Event, Ordering, State, Transfer};
use crate::{DeviceCard, DeviceId, Pairing, RequestId, devices::stored_cards};

/// Each delivery is a complete replacement. Slow consumers never need to
/// replay actions or reconstruct trust from a sequence of UI notifications.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub epoch: RequestId,
    pub revision: u64,
    // Full reads include identity, pairing and discovery, even when device rows compare equal.
    profile_revision: u64,
    pub local_id: DeviceId,
    pub local_name: String,
    pub name_overridden: bool,
    /// Revision of the latest device, proximity or read-status change.
    pub devices_revision: u64,
    pub devices: Arc<[DeviceCard]>,
    pub paired_count: usize,
    /// A manual discovery burst. Only this exact request can be cancelled.
    pub scan: Option<RequestId>,
    /// A recent endpoint is a dial hint, not proof of a connection or trust.
    pub nearby: Arc<HashSet<DeviceId>>,
    pub transfers: Arc<[Transfer]>,
    pub(super) alerts: super::transfers::Alerts,
    pub plugins: Arc<super::plugins::PluginLibrary>,
    pub pairing: Option<Pairing>,
    pub pointer: Option<crate::PointerSession>,
    pub notice: Option<Event>,
}

impl Snapshot {
    /// Other pages show counts and prompts but never the transferred byte count.
    /// Compare against the actual subscriber baseline because deliveries may be coalesced.
    pub fn only_progress_since(&self, old: &Self) -> bool {
        self.epoch == old.epoch
            && self.revision > old.revision
            && self.profile_revision == old.profile_revision
            && Arc::ptr_eq(&self.plugins, &old.plugins)
            && self.pointer == old.pointer
            && self.alerts == old.alerts
            && self.transfers.len() == old.transfers.len()
            && self
                .transfers
                .iter()
                .zip(old.transfers.iter())
                .all(|(next, prev)| next.id == prev.id && next.status == prev.status)
    }

    pub fn devices_unavailable(&self) -> bool {
        self.notice == Some(Event::DeviceRead)
    }

    // Only fields visible to device-list participate. Discovery timestamps, addresses,
    // hidden peers and private management activity must never trigger a guest.
    fn visible_targets(
        &self,
    ) -> impl Iterator<Item = (DeviceId, &str, synra_plugin_api::DevicePlatform, bool)> {
        self.devices.iter().filter_map(|card| {
            if !card.paired || card.blocked {
                return None;
            }
            Some((
                card.device_id,
                card.display_name.as_str(),
                synra_plugin_api::DevicePlatform::parse(&card.platform)?,
                self.nearby.contains(&card.device_id),
            ))
        })
    }

    fn read(state: &State, epoch: RequestId, revision: u64) -> Result<Self> {
        let devices = stored_cards(&state.db.lock(), || Ok(()))?;
        let (local_id, local_name, nearby, desk) = {
            let host = state.kernel.lock();
            let now = now_ms();
            let nearby = host
                .discovery()
                .iter()
                .filter_map(|d| host.recent_address(d.device_id, now).map(|_| d.device_id))
                .collect();
            (
                host.device_id(),
                host.announced_name().to_owned(),
                nearby,
                host.pairing(),
            )
        };
        let (transfers, alerts) = state.transfers.view();
        Ok(Self {
            epoch,
            revision,
            profile_revision: revision,
            local_id,
            local_name,
            name_overridden: state.name_overridden,
            paired_count: devices
                .iter()
                .filter(|card| card.paired && !card.blocked)
                .count(),
            devices_revision: revision,
            devices: devices.into(),
            scan: state.scan.current(),
            nearby: Arc::new(nearby),
            transfers,
            alerts,
            plugins: state.library.lock().clone(),
            pairing: desk.pending(),
            pointer: state.pointer_snapshot(),
            notice: *state.notice.lock(),
        })
    }
}

pub type Subscription = Receiver<Arc<Snapshot>>;

pub(super) struct Hub {
    pub(super) current: Arc<Snapshot>,
    subscribers: Vec<Sender<Arc<Snapshot>>>,
    journal: super::Journal,
    closed: bool,
}

#[cfg(feature = "test-peer")]
impl super::Host {
    /// Count live consumers even before the next publication prunes closed senders.
    pub fn active_snapshot_subscriptions(&self) -> usize {
        self.hub
            .lock()
            .subscribers
            .iter()
            .filter(|tx| !tx.is_closed())
            .count()
    }
}

impl Hub {
    pub(super) fn new(state: &State) -> Result<Self> {
        Ok(Self {
            current: Arc::new(Snapshot::read(state, RequestId::new(), 0)?),
            subscribers: Vec::new(),
            journal: state.journal.clone(),
            closed: false,
        })
    }

    pub(super) fn subscribe(&mut self) -> Subscription {
        let (tx, rx) = async_channel::bounded(1);
        if !self.closed {
            self.subscribers.retain(|s| !s.is_closed());
            let _ = tx.try_send(self.current.clone());
            self.subscribers.push(tx);
        }
        rx
    }

    fn publish(&mut self, mut next: Snapshot) {
        if self.closed {
            return;
        }
        if !Arc::ptr_eq(&self.current.devices, &next.devices)
            && self.current.devices == next.devices
        {
            next.devices = self.current.devices.clone();
        }
        if next.nearby == self.current.nearby {
            next.nearby = self.current.nearby.clone();
        }
        next.devices_revision = if Arc::ptr_eq(&self.current.devices, &next.devices)
            && Arc::ptr_eq(&self.current.nearby, &next.nearby)
            && self.current.devices_unavailable() == next.devices_unavailable()
        {
            self.current.devices_revision
        } else {
            next.revision
        };
        let next = Arc::new(next);
        // Full snapshots already include the authoritative state of every
        // prompt and permission. Never put recovery markers in this same slot.
        let mut replaced = 0;
        self.subscribers
            .retain(|tx| match tx.force_send(next.clone()) {
                Ok(previous) => {
                    replaced += u64::from(previous.is_some());
                    true
                }
                Err(_) => false,
            });
        self.current = next;
        if replaced != 0 {
            self.journal.coalesced(replaced);
        }
    }

    pub(super) fn close(&mut self, transfers: Arc<[Transfer]>) {
        // All connection threads have exited. A subscriber resuming after
        // shutdown must never see an actionable prompt or an active socket.
        self.publish(Snapshot {
            revision: self.current.revision + 1,
            profile_revision: self.current.revision + 1,
            scan: None,
            pairing: None,
            pointer: None,
            transfers,
            plugins: Arc::default(),
            nearby: Arc::default(),
            ..(*self.current).clone()
        });
        self.closed = true;
        self.subscribers.clear();
    }
}

pub(super) fn run(state: &State, changes: &Receiver<()>, hub: &Mutex<Hub>) {
    // The empty error screen is never a device snapshot. Keep at most one
    // comparison point across failed reads or a full notification queue.
    let mut pending: Option<Arc<Snapshot>> = None;
    // A change during a read leaves a dirty bit in the single-slot channel.
    // Only this thread assigns revisions. No hub lock is held during I/O.
    while changes.recv_blocking().is_ok() && !state.stop.is_cancelled() {
        let previous = hub.lock().current.clone();
        let revision = previous.revision + 1;
        if !state.devices_dirty.swap(false, Ordering::AcqRel) {
            // Progress never requires a full SQLite query or device-list rebuild.
            let (transfers, alerts) = state.transfers.view();
            let pointer = state.pointer_snapshot();
            hub.lock().publish(Snapshot {
                pointer,
                revision,
                transfers,
                alerts,
                plugins: state.library.lock().clone(),
                ..(*previous).clone()
            });
            continue;
        }
        let read = Snapshot::read(state, previous.epoch, revision);
        let baseline = pending.take().unwrap_or_else(|| previous.clone());
        let watching = state.events.watches_devices();
        let changed = read
            .as_ref()
            .is_ok_and(|next| watching && baseline.visible_targets().ne(next.visible_targets()));
        let failed = read.is_err();
        if failed {
            state.journal.record(Event::DeviceRead);
        }
        let next = read.unwrap_or_else(|_| {
            let (transfers, alerts) = state.transfers.view();
            Snapshot {
                revision,
                profile_revision: revision,
                devices: Arc::default(),
                scan: state.scan.current(),
                paired_count: 0,
                nearby: Arc::default(),
                transfers,
                alerts,
                plugins: state.library.lock().clone(),
                pairing: None,
                pointer: state.pointer_snapshot(),
                notice: Some(Event::DeviceRead),
                ..(*previous).clone()
            }
        });
        hub.lock().publish(next);
        if changed && let Err(error) = state.events.notify_devices_changed(previous.local_id) {
            state.journal.record(Event::DeviceEvent);
            pending = Some(baseline);
            tracing::warn!(
                code = error.code.as_str(),
                "device change notification refused"
            );
        } else if failed && watching {
            pending = Some(baseline);
        }
    }
}
