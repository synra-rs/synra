use super::{CAPACITY, Event};
use std::{collections::VecDeque, sync::Arc, time::Instant};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub elapsed_ms: u64,
    pub event: Event,
}

#[derive(Clone)]
pub struct Journal(Arc<Mutex<History>>);

struct History {
    start: Instant,
    entries: VecDeque<Entry>,
    coalesced: u64,
    subscribers: Vec<Sender<()>>,
}

impl History {
    fn notify(&mut self) {
        self.subscribers.retain(|tx| tx.force_send(()).is_ok());
    }
}

impl Journal {
    pub(in crate::live) fn new() -> Self {
        Self(Arc::new(Mutex::new(History {
            start: Instant::now(),
            entries: VecDeque::with_capacity(CAPACITY),
            coalesced: 0,
            subscribers: Vec::new(),
        })))
    }

    pub(in crate::live) fn record(&self, event: Event) {
        let mut history = self.0.lock();
        let entry = Entry {
            id: history.entries.back().map_or(1, |last| last.id + 1),
            elapsed_ms: history.start.elapsed().as_millis() as u64,
            event,
        };
        if history.entries.len() == CAPACITY {
            history.entries.pop_front();
        }
        history.entries.push_back(entry);
        history.notify();
    }

    /// Count replaced deliveries per subscriber, separately from discarded log entries.
    pub fn coalesced_snapshots(&self) -> u64 {
        self.0.lock().coalesced
    }

    pub(in crate::live) fn coalesced(&self, replaced: u64) {
        let mut history = self.0.lock();
        history.coalesced = history.coalesced.saturating_add(replaced);
        history.notify();
    }

    /// The desktop records this on the first frame after building the live home view.
    pub fn mark_home_ready(&self) {
        self.record(Event::HomeReady);
    }

    /// Subscribe before reading. Notifications only mean there may be newer
    /// entries. A stalled reader costs one wakeup, never one message per event.
    pub fn subscribe(&self) -> Receiver<()> {
        let (tx, rx) = async_channel::bounded(1);
        let mut history = self.0.lock();
        history.subscribers.retain(|tx| !tx.is_closed());
        history.subscribers.push(tx);
        rx
    }

    #[cfg(test)]
    pub(super) fn subscriber_count(&self) -> usize {
        self.0.lock().subscribers.len()
    }

    pub fn after(&self, id: u64) -> Vec<Entry> {
        let history = self.0.lock();
        let entries = &history.entries;
        let start = entries.partition_point(|entry| entry.id <= id);
        entries.range(start..).copied().collect()
    }
}
