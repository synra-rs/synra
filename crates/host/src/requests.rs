use crate::{Snapshot, Transfer, TransferAction, TransferState};

impl Transfer {
    /// The trusted prompt supplies the action, never the remote filename.
    pub fn acceptance(&self) -> TransferAction {
        if self.status == TransferState::Reviewing {
            TransferAction::AcceptAndInstall(self.id)
        } else if self.is_plugin() {
            TransferAction::Inspect(self.id)
        } else {
            TransferAction::Accept(self.id)
        }
    }
}

impl Snapshot {
    pub fn prompt(&self) -> Option<crate::RequestId> {
        self.questions.first().copied()
    }

    /// Keep the previous presentation order, even when delivery is coalesced.
    pub(crate) fn queue_questions(&mut self, previous: &[crate::RequestId]) {
        let mut eligible: Vec<_> = self
            .pairing
            .iter()
            .map(|p| p.id())
            .chain(
                self.transfers
                    .iter()
                    .filter(|t| t.status.awaiting() && !t.deferred)
                    .map(|t| t.id),
            )
            .collect();
        eligible.sort_by_key(|id| {
            previous
                .iter()
                .position(|old| old == id)
                .unwrap_or(usize::MAX)
        });
        self.questions = eligible;
    }
}
