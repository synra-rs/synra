//! One delivery worker, woken on local removal and fresh discovery.
//! The database owns the packet. The in-memory index only limits retries.
use std::{
    collections::HashMap,
    net::SocketAddr,
    time::{Duration, Instant},
};

use anyhow::Result;
use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use synra_core::listener::revocation;
use synra_store::{SynraDb, sqlite::now_ms};

use super::{Event, State};
use crate::DeviceId;

struct Retry {
    next: Instant,
    delay: Duration,
}

impl Retry {
    fn ready() -> Self {
        Self {
            next: Instant::now(),
            delay: Duration::from_secs(5),
        }
    }

    // A peer on an older build or a lost receipt should not cause a
    // connection on every announcement. Manual re-pair bypasses this delay.
    fn defer(&mut self) {
        self.next = Instant::now() + self.delay;
        self.delay = (self.delay * 2).min(Duration::from_secs(300));
    }
}

pub(super) struct Queue {
    pending: Mutex<HashMap<DeviceId, Retry>>,
    sending: Mutex<()>,
    wake: Sender<()>,
}

impl Queue {
    pub(super) fn load(db: &SynraDb) -> Result<(Self, Receiver<()>)> {
        let (wake, rx) = async_channel::bounded(1);
        let mut pending = HashMap::new();
        for id in db.pending_revocations()? {
            pending.insert(id.parse()?, Retry::ready());
        }
        let queue = Self {
            pending: Mutex::new(pending),
            sending: Mutex::new(()),
            wake,
        };
        Ok((queue, rx))
    }

    pub(super) fn schedule(&self, peer: DeviceId) {
        self.pending.lock().insert(peer, Retry::ready());
        let _ = self.wake.try_send(());
    }

    pub(super) fn discovered(&self, peer: DeviceId) {
        if self
            .pending
            .lock()
            .get(&peer)
            .is_some_and(|at| at.next <= Instant::now())
        {
            let _ = self.wake.try_send(());
        }
    }

    pub(super) fn close(&self) {
        self.wake.close();
    }
}

impl State {
    pub(super) fn end_relationship(&self, peer: DeviceId, event: Event) {
        self.transfers.interrupt(Some(peer));
        self.approval.discard_if(|request| request.peer == peer);
        self.stop_pointer_if(|request| request.peer == peer);
        self.report(event);
    }

    pub(super) fn deliver_pending(&self, wake: &Receiver<()>) {
        while wake.recv_blocking().is_ok() {
            let due: Vec<_> = self
                .revocations
                .pending
                .lock()
                .iter()
                .filter_map(|(peer, at)| (at.next <= Instant::now()).then_some(*peer))
                .collect();
            for peer in due {
                if self.stop.is_cancelled() {
                    return;
                }
                let address = self.kernel.lock().recent_address(peer, now_ms());
                if let Some(address) = address {
                    self.deliver_revocation(peer, address);
                }
            }
        }
    }

    // An immediate re-pair waits for any in-flight delivery, never for user approval.
    pub(super) fn deliver_revocation(&self, peer: DeviceId, address: SocketAddr) {
        let queue = &self.revocations;
        if !queue.pending.lock().contains_key(&peer) {
            return;
        }
        let _sending = queue.sending.lock();
        let id = peer.to_string();
        let notice = self.db.lock().pending_revocation(&id);
        let Ok(Some((receipt, packet))) = notice else {
            self.refresh_delivery(peer);
            return;
        };
        if revocation::deliver(&self.kernel, address, peer, &receipt, &packet) {
            let _ = self.db.lock().acknowledge_revocation(&id, &receipt);
        }
        self.refresh_delivery(peer);
    }

    fn refresh_delivery(&self, peer: DeviceId) {
        let db = self.db.lock();
        let mut pending = self.revocations.pending.lock();
        if matches!(db.pending_revocation(&peer.to_string()), Ok(None)) {
            pending.remove(&peer);
        } else {
            pending.entry(peer).or_insert_with(Retry::ready).defer();
        }
    }
}
