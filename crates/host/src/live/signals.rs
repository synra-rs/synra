//! Coalesce UI changes without turning every progress event into a device read.
use async_channel::{Receiver, Sender};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Change {
    Progress,
    Status,
    Devices,
}

#[derive(Clone)]
pub(super) struct Signals {
    wake: Sender<()>,
    dirty: Arc<AtomicU8>,
}

impl Signals {
    pub(super) fn channel() -> (Self, Receiver<()>) {
        let (wake, changes) = async_channel::bounded(1);
        (
            Self {
                wake,
                dirty: Arc::default(),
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
        self.dirty.store(Change::Devices as u8, Ordering::Release);
        self.refresh();
    }

    pub(super) fn status(&self) {
        self.dirty.fetch_max(Change::Status as u8, Ordering::AcqRel);
        self.refresh();
    }

    pub(super) fn pending(&self) -> bool {
        self.dirty.load(Ordering::Acquire) == Change::Devices as u8
    }

    pub(super) fn take(&self) -> Change {
        match self.dirty.swap(0, Ordering::AcqRel) {
            0 => Change::Progress,
            1 => Change::Status,
            _ => Change::Devices,
        }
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
    signals.status();
    signals.refresh();
    assert!(changes.try_recv().is_ok());
    assert_eq!(signals.take(), Change::Devices);
    assert_eq!(signals.take(), Change::Progress);
    signals.status();
    signals.refresh();
    assert!(changes.try_recv().is_ok());
    assert_eq!(signals.take(), Change::Status);
    assert!(changes.try_recv().is_err());
}
