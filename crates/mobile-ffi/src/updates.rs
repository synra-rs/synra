use super::{Home, PluginCatalog};

#[derive(uniffi::Record)]
pub struct Applied {
    pub epoch: String,
    pub revision: u64,
    pub library_revision: u64,
}

#[derive(uniffi::Record)]
pub struct AppUpdate {
    pub home: Home,
    pub catalog: Option<PluginCatalog>,
}

impl AppUpdate {
    pub(crate) fn project(snapshot: &synra_host::Snapshot, previous: Option<Applied>) -> Self {
        let Some(old) = previous else {
            return Self {
                home: snapshot.into(),
                catalog: Some(snapshot.into()),
            };
        };
        let home = Home::after(snapshot, &old.epoch, old.revision);
        let changed = old.epoch != home.epoch || old.library_revision != home.library_revision;
        Self {
            home,
            catalog: changed.then(|| snapshot.into()),
        }
    }
}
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
    pub async fn next_update(&self, previous: Option<Applied>) -> Option<AppUpdate> {
        let snapshot = self.receiver.recv().await.ok()?;
        if self.cancelled.load(Ordering::Acquire) {
            return None;
        }
        Some(AppUpdate::project(&snapshot, previous))
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.receiver.close();
    }
}
