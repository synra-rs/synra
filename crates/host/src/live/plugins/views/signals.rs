//! One replaceable hint per open page. Shutdown always wins over a queued hint.
use super::{Lease, PluginKey};
use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use synra_core::dispatch::plugins::PluginChange;
use synra_protocol::PluginId;

mod deadline;
#[cfg(test)]
mod tests;
use deadline::Deadline;

pub struct PageChanges {
    hints: Receiver<()>,
    deadline: Arc<Deadline>,
    // This handle lets a pending read await closure without consuming a refresh hint.
    wake: Sender<()>,
}

impl PageChanges {
    /// A reopened page may have the same plugin key and revision, but a new lease.
    pub fn belongs_to(&self, page: &super::PluginPage) -> bool {
        self.wake.same_channel(&page.lease.wake)
    }

    /// Stop waiting for a timer or background read as soon as this page is revoked.
    /// Only the wait is cancelled. The worker still owns any accepted guest call.
    pub async fn while_active<T>(&self, wait: impl Future<Output = T>) -> Option<T> {
        futures_lite::future::or(
            async {
                self.wake.closed().await;
                None
            },
            async {
                let result = wait.await;
                (!self.wake.is_closed()).then_some(result)
            },
        )
        .await
    }

    /// False means the lease ended. A true result calls for a fresh, authorized read.
    pub async fn changed(&self) -> bool {
        futures_lite::future::or(
            async {
                let _ = self.hints.recv().await;
            },
            self.deadline.wait(),
        )
        .await;
        !self.hints.is_closed()
    }

    /// After a coalescing delay, a single read covers all hints received so far.
    pub fn coalesce(&self) -> bool {
        let _ = self.hints.try_recv();
        !self.hints.is_closed()
    }
}

pub(super) struct Signal {
    pub(super) clipboard: super::clipboard::Bridge,
    pub(super) input: Mutex<Option<Arc<super::input::Control>>>,
    wake: Sender<()>,
    deadline: Arc<Deadline>,
    active: AtomicBool,
    // Even generations are visible, odd generations are hidden. Only the foreground
    // changes visibility. Hiding and immediately resuming still invalidates queued work.
    visibility: AtomicU64,
    discarded: AtomicBool,
}

impl Drop for Signal {
    fn drop(&mut self) {
        // PageChanges owns a sender for closed(), so dropping the lease must
        // explicitly wake any observer still holding that sender.
        self.wake.close();
    }
}

impl Signal {
    pub(super) fn new() -> (Lease, PageChanges) {
        let (wake, rx) = async_channel::bounded(1);
        let deadline = Arc::new(Deadline::new());
        let lease = Arc::new(Self {
            clipboard: Default::default(),
            input: Mutex::new(None),
            wake: wake.clone(),
            deadline: deadline.clone(),
            active: AtomicBool::new(true),
            visibility: AtomicU64::new(0),
            discarded: AtomicBool::new(false),
        });
        (
            lease,
            PageChanges {
                hints: rx,
                deadline,
                wake,
            },
        )
    }

    pub(super) fn refresh_at(&self, deadline: u64) -> anyhow::Result<()> {
        self.deadline.set(&[deadline])
    }

    pub(super) fn refresh_schedule(&self, deadlines: &[u64]) -> anyhow::Result<()> {
        self.deadline.set(deadlines)
    }

    pub(super) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub(super) fn discarded(&self) -> bool {
        self.discarded.load(Ordering::Acquire)
    }

    pub(super) fn suspended(&self) -> bool {
        self.generation() & 1 != 0
    }

    pub(super) fn generation(&self) -> u64 {
        self.visibility.load(Ordering::Acquire)
    }

    pub(super) fn current(&self, generation: u64) -> bool {
        self.active() && generation & 1 == 0 && self.generation() == generation
    }

    pub(super) fn set_suspended(&self, suspended: bool) {
        if self.suspended() != suspended {
            self.visibility.fetch_add(1, Ordering::Release);
            if suspended {
                self.stop_input();
            }
        }
    }

    pub(super) fn close(&self) {
        self.active.store(false, Ordering::Release);
        self.stop_input();
        self.wake.close();
    }

    pub(super) fn dirty(&self) {
        if !self.suspended() {
            let _ = self.wake.try_send(());
        }
    }
}

struct Watch {
    key: PluginKey,
    lease: Lease,
    progress: bool,
}

/// Entries are installed and removed by the plugin worker. No guest or host lock
/// is acquired under this mutex. An idle profile has no per-plugin queues.
#[derive(Default)]
pub(in crate::live) struct ViewSignals(Mutex<HashMap<PluginId, Watch>>);

impl ViewSignals {
    pub(super) fn attach(&self, key: &PluginKey, lease: &Lease, progress: bool) {
        self.0.lock().insert(
            key.id.clone(),
            Watch {
                key: key.clone(),
                lease: lease.clone(),
                progress,
            },
        );
    }

    pub(super) fn lease(&self, id: &PluginId, revision: i64) -> Option<Lease> {
        self.0
            .lock()
            .get(id)
            .filter(|watch| watch.key.revision == revision)
            .map(|watch| watch.lease.clone())
    }

    pub(super) fn detach(&self, id: &PluginId) {
        self.0.lock().remove(id);
    }

    pub(in crate::live::plugins) fn guest(&self, id: &PluginId, change: PluginChange) {
        let pages = self.0.lock();
        let Some(page) = pages.get(id) else { return };
        match change {
            PluginChange::Updated => page.lease.dirty(),
            PluginChange::Discarded => {
                page.lease.discarded.store(true, Ordering::Release);
                page.lease.close();
            }
        }
    }

    pub(in crate::live) fn transfer(&self, owner: &PluginKey) {
        let pages = self.0.lock();
        if let Some(page) = pages.get(&owner.id)
            && page.progress
            && page.key == *owner
        {
            page.lease.dirty();
        }
    }
}
