mod notices;

use std::{collections::HashSet, sync::Arc};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use synra_store::sqlite::now_ms;

use super::{Event, State, Transfer, signals::Change};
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
    pub(crate) questions: Vec<RequestId>,
    pub transfers: Arc<[Transfer]>,
    pub plugins: Arc<super::plugins::PluginLibrary>,
    pub pairing: Option<Pairing>,
    pub pointer: Option<crate::PointerSession>,
    pub applications: Arc<[super::AppName]>,
    pub approval: Option<super::ActionPrompt>,
    pub notice: Option<Event>,
}

impl Snapshot {
    /// Compare against the actual subscriber baseline because deliveries may be coalesced.
    pub fn only_progress_since(&self, old: &Self) -> bool {
        self.epoch == old.epoch
            && self.revision > old.revision
            && self.profile_revision == old.profile_revision
            && Arc::ptr_eq(&self.plugins, &old.plugins)
            && self.pointer == old.pointer
            && self.approval == old.approval
            && Arc::ptr_eq(&self.applications, &old.applications)
            && self.transfers.len() == old.transfers.len()
            && self
                .transfers
                .iter()
                .zip(old.transfers.iter())
                .all(|(next, prev)| {
                    next.id == prev.id
                        && next.status == prev.status
                        && next.deferred == prev.deferred
                })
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

    fn read(state: &State, epoch: RequestId, revision: u64) -> Self {
        // A damaged device row must not prevent startup. Expose no partial
        // relationships or actionable prompts until the entire read succeeds.
        let read = stored_cards(state.db.lock(), || Ok(()));
        #[cfg(test)]
        if let Some(simulation) = &state.simulation {
            let hook = simulation.after_device_read.lock().take();
            if let Some(hook) = hook {
                hook();
            }
        }
        let unavailable = read.is_err();
        let devices = read.unwrap_or_default();
        let notice = if unavailable {
            state.journal.record(Event::DeviceRead);
            Some(Event::DeviceRead)
        } else {
            *state.notice.lock()
        };
        let (local_id, local_name, nearby, desk) = {
            let host = state.kernel.lock();
            let now = now_ms();
            let nearby = if unavailable {
                HashSet::new()
            } else {
                host.discovery()
                    .iter()
                    .filter_map(|d| host.recent_address(d.device_id, now).map(|_| d.device_id))
                    .collect()
            };
            (
                host.device_id(),
                host.announced_name().to_owned(),
                nearby,
                host.pairing(),
            )
        };
        let transfers = state.transfers.snapshot();
        Self {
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
            questions: Vec::new(),
            transfers,
            applications: state.approval.names(),
            plugins: state.library.lock().clone(),
            pairing: if unavailable { None } else { desk.pending() },
            pointer: state.visible_pointer(),
            approval: if unavailable {
                None
            } else {
                state.approval.prompt()
            },
            notice,
        }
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
    pub(super) fn new(state: &State) -> Self {
        Self {
            current: Arc::new(Snapshot::read(state, RequestId::new(), 0)),
            subscribers: Vec::new(),
            journal: state.journal.clone(),
            closed: false,
        }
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
        next.queue_questions(&self.current.questions);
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
            approval: None,
            applications: Arc::default(),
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
    let mut notices = notices::DeviceNotices::default();
    // A change during a read leaves a dirty bit in the single-slot channel.
    // Only this thread assigns revisions. No hub lock is held during I/O.
    while notices.wait(state, changes) && !state.stop.is_cancelled() {
        let previous = hub.lock().current.clone();
        let revision = previous.revision + 1;
        let change = state.signals.take();
        if change != Change::Devices {
            // Progress never requires a full SQLite query or device-list rebuild.
            let transfers = state.transfers.snapshot();
            let pointer = state.visible_pointer();
            let approval = (!previous.devices_unavailable())
                .then(|| state.approval.prompt())
                .flatten();
            let mut next = Snapshot {
                pointer,
                approval,
                revision,
                transfers,
                applications: state.approval.names(),
                plugins: state.library.lock().clone(),
                ..(*previous).clone()
            };
            if change == Change::Status {
                next.profile_revision = revision;
                next.scan = state.scan.current();
                if !previous.devices_unavailable() {
                    next.notice = *state.notice.lock();
                }
            }
            hub.lock().publish(next);
            continue;
        }
        let next = Snapshot::read(state, previous.epoch, revision);
        let local = next.local_id;
        let notify = notices.compare(state, previous, &next);
        hub.lock().publish(next);
        if notify {
            notices.notify(state, local);
        }
    }
}
