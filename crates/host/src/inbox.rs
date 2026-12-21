use crate::{Snapshot, Transfer, TransferAction, TransferState};

impl Transfer {
    /// The trusted inbox supplies the action, never the remote filename.
    pub fn acceptance(&self) -> TransferAction {
        if self.is_plugin() {
            TransferAction::AcceptAndInstall(self.id)
        } else {
            TransferAction::Accept(self.id)
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct InboxStats {
    pub active: usize,
    pub pending_files: u32,
    pub receiving_files: u32,
    pub pending_packages: u32,
    pub received_packages: u32,
}

impl Snapshot {
    pub fn inbox_stats(&self) -> InboxStats {
        let mut stats = InboxStats::default();
        for row in self.transfers.iter() {
            stats.record(row.is_plugin(), row.status);
        }
        stats
    }
}

impl InboxStats {
    fn record(&mut self, package: bool, status: TransferState) {
        use TransferState::*;
        self.active += usize::from(status.active());
        match (package, status) {
            (false, Pending) => self.pending_files += 1,
            (false, Receiving) => self.receiving_files += 1,
            (true, Pending) => self.pending_packages += 1,
            (true, Received) => self.received_packages += 1,
            _ => {}
        }
    }
}

#[test]
fn inbox_counts_separate_offers_from_active_and_completed_work() {
    use TransferState::*;
    let mut stats = InboxStats::default();
    for state in [Pending, Receiving, Cancelling, Received, Cancelled] {
        stats.record(false, state);
        stats.record(true, state);
    }
    assert_eq!(
        stats,
        InboxStats {
            active: 6,
            pending_files: 1,
            receiving_files: 1,
            pending_packages: 1,
            received_packages: 1
        }
    );
}
