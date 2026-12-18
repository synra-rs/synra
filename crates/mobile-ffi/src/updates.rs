use super::Home;
use std::sync::atomic::{AtomicBool, Ordering};
use synra_host::Subscription;

/// One consumer per subscription. Host overwrites a single queued snapshot.
/// The language runtime awaits the next update without blocking a UI thread.
#[derive(uniffi::Object)]
pub struct Updates {
    receiver: Subscription,
    cancelled: AtomicBool,
}

impl Updates {
    pub(super) fn new(receiver: Subscription) -> Self {
        Self {
            receiver,
            cancelled: AtomicBool::new(false),
        }
    }
}

#[uniffi::export]
impl Updates {
    pub async fn next_snapshot(&self) -> Option<Home> {
        let snapshot = self.receiver.recv().await.ok()?;
        if self.cancelled.load(Ordering::Acquire) {
            return None;
        }
        Some(Home::from(snapshot.as_ref()))
    }

    /// The caller supplies the last fully applied publication, never a producer-side guess.
    pub async fn next_after(&self, epoch: String, revision: u64) -> Option<Home> {
        let snapshot = self.receiver.recv().await.ok()?;
        if self.cancelled.load(Ordering::Acquire) {
            return None;
        }
        Some(Home::after(&snapshot, &epoch, revision))
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.receiver.close();
    }
}
