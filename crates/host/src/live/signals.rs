//! Coalesce UI changes without turning every progress event into a device read.
use async_channel::{Receiver, Sender};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub(super) struct Signals {
    wake: Sender<()>,
    devices: Arc<AtomicBool>,
}

impl Signals {
    pub(super) fn channel() -> (Self, Receiver<()>) {
        let (wake, changes) = async_channel::bounded(1);
        (
            Self {
                wake,
                devices: Arc::default(),
            },
            changes,
        )
    }

    pub(super) fn progress(&self) -> Sender<()> {
        self.wake.clone()
    }

    pub(super) fn refresh(&self) {
        let _ = self.wake.try_send(());
    }

    pub(super) fn invalidate(&self) {
        self.devices.store(true, Ordering::Release);
        self.refresh();
    }

    pub(super) fn pending(&self) -> bool {
        self.devices.load(Ordering::Acquire)
    }

    pub(super) fn take_devices(&self) -> bool {
        self.devices.swap(false, Ordering::AcqRel)
    }

    pub(super) fn close(&self) {
        self.wake.close();
    }
}

#[test]
fn coalesced_progress_cannot_mask_a_device_change() {
    let (signals, changes) = Signals::channel();
    signals.refresh();
    signals.invalidate();
    signals.refresh();
    assert!(changes.try_recv().is_ok());
    assert!(signals.take_devices());
    assert!(!signals.take_devices());
    assert!(changes.try_recv().is_err());
}
