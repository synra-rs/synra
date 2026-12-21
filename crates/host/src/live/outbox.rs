//! Bound the whole profile, serialize sends per peer and let other peers
//! progress while a socket waits for an admission receipt.
use parking_lot::{Condvar, Mutex};
use std::collections::{HashSet, VecDeque};
use synra_core::plugin_events::DeviceEvent;
use synra_protocol::DeviceId;

pub(super) const WORKERS: [&str; 3] = ["event-sender", "event-sender-2", "event-sender-3"];
const CAPACITY: usize = 16;
// A single stalled peer cannot fill all waiting slots.
const PER_PEER: usize = CAPACITY / 2;

pub(super) struct Outbox<T = DeviceEvent> {
    state: Mutex<Queue<T>>,
    ready: Condvar,
}

struct Queue<T> {
    pending: VecDeque<(DeviceId, T)>,
    active: HashSet<DeviceId>,
    closed: bool,
}

impl<T> Default for Outbox<T> {
    fn default() -> Self {
        Self {
            state: Mutex::new(Queue {
                pending: VecDeque::new(),
                active: HashSet::new(),
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }
}

pub(super) struct Lease<'a, T>(&'a Outbox<T>, DeviceId);

impl<T> Drop for Lease<'_, T> {
    fn drop(&mut self) {
        self.0.state.lock().active.remove(&self.1);
        self.0.ready.notify_one();
    }
}

impl Outbox {
    pub(super) fn try_send(&self, event: DeviceEvent) -> Result<(), ()> {
        self.enqueue(event.target(), event)
    }
}

impl<T> Outbox<T> {
    fn enqueue(&self, peer: DeviceId, event: T) -> Result<(), ()> {
        let mut queue = self.state.lock();
        if queue.closed
            || queue.pending.len() == CAPACITY
            || queue.pending.iter().filter(|(id, _)| *id == peer).count() >= PER_PEER
        {
            return Err(());
        }
        queue.pending.push_back((peer, event));
        drop(queue);
        self.ready.notify_one();
        Ok(())
    }

    pub(super) fn next(&self) -> Option<(T, Lease<'_, T>)> {
        let mut queue = self.state.lock();
        while !queue.closed {
            if let Some(index) = queue
                .pending
                .iter()
                .position(|(id, _)| !queue.active.contains(id))
            {
                let (peer, event) = queue.pending.remove(index)?;
                queue.active.insert(peer);
                return Some((event, Lease(self, peer)));
            }
            self.ready.wait(&mut queue);
        }
        None
    }

    pub(super) fn close(&self) {
        let mut queue = self.state.lock();
        queue.closed = true;
        queue.pending.clear();
        drop(queue);
        self.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_peer_preserves_fifo_without_blocking_another_peer() {
        let outbox = Outbox::default();
        let (a, b) = (DeviceId::new(), DeviceId::new());
        outbox.enqueue(a, 1).unwrap();
        outbox.enqueue(a, 2).unwrap();
        outbox.enqueue(b, 3).unwrap();
        let (first, held) = outbox.next().unwrap();
        assert_eq!(first, 1);
        assert_eq!(outbox.next().unwrap().0, 3);
        drop(held);
        assert_eq!(outbox.next().unwrap().0, 2);
        for n in 0..PER_PEER {
            outbox.enqueue(a, n).unwrap();
        }
        assert!(outbox.enqueue(a, 0).is_err());
        for n in 0..PER_PEER {
            outbox.enqueue(b, n).unwrap();
        }
        assert!(outbox.enqueue(DeviceId::new(), 0).is_err());
        outbox.close();
        assert!(outbox.next().is_none());
        assert!(outbox.enqueue(b, 0).is_err());
    }
}
