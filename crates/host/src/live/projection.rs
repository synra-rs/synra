use std::{collections::HashSet, sync::Arc};

use anyhow::Result;
use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use synra_store::sqlite::now_ms;

use super::State;
use crate::{DeviceCard, DeviceId, Pairing, RequestId, devices::stored_cards};

/// Each delivery is a complete replacement. Slow consumers never need to
/// replay actions or reconstruct trust from a sequence of UI notifications.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub epoch: RequestId,
    pub revision: u64,
    pub local_id: DeviceId,
    pub local_name: String,
    pub devices: Arc<[DeviceCard]>,
    /// A recent endpoint is a dial hint, not proof of a connection or trust.
    pub nearby: HashSet<DeviceId>,
    pub pairing: Option<Pairing>,
    pub notice: Option<String>,
}

impl Snapshot {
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
        Ok(Self {
            epoch,
            revision,
            local_id,
            local_name,
            devices: devices.into(),
            nearby,
            pairing: desk.pending(),
            notice: state.notice.lock().clone(),
        })
    }
}

pub type Subscription = Receiver<Arc<Snapshot>>;

pub(super) struct Hub {
    pub(super) current: Arc<Snapshot>,
    subscribers: Vec<Sender<Arc<Snapshot>>>,
    closed: bool,
}

impl Hub {
    pub(super) fn new(state: &State) -> Result<Self> {
        Ok(Self {
            current: Arc::new(Snapshot::read(state, RequestId::new(), 0)?),
            subscribers: Vec::new(),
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
        if self.current.devices == next.devices {
            next.devices = self.current.devices.clone();
        }
        let next = Arc::new(next);
        self.subscribers
            .retain(|tx| tx.force_send(next.clone()).is_ok());
        self.current = next;
    }

    pub(super) fn close(&mut self) {
        self.closed = true;
        self.subscribers.clear();
    }
}

pub(super) fn run(state: &State, changes: &Receiver<()>, hub: &Mutex<Hub>) {
    // A change during a read leaves a dirty bit in the single-slot channel.
    // Only this thread assigns revisions. No hub lock is held during I/O.
    while changes.recv_blocking().is_ok() && !state.stop.is_cancelled() {
        let previous = hub.lock().current.clone();
        let revision = previous.revision + 1;
        let next = Snapshot::read(state, previous.epoch, revision).unwrap_or_else(|e| Snapshot {
            revision,
            devices: Arc::default(),
            nearby: HashSet::new(),
            pairing: None,
            notice: Some(format!("无法读取设备资料 · {e}")),
            ..(*previous).clone()
        });
        hub.lock().publish(next);
    }
}
