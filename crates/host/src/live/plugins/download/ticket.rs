use std::sync::{Arc, OnceLock};

/// Each registry download has one terminal decision. A queued candidate
/// still belongs to the original request, even after its window disappears.
#[derive(Clone, Default)]
pub struct DownloadTicket(Arc<OnceLock<Decision>>);

enum Decision {
    Cancel,
    Publish,
}

impl DownloadTicket {
    /// True only for the first cancellation before the worker accepts the review.
    #[must_use]
    pub fn cancel(&self) -> bool {
        self.0.set(Decision::Cancel).is_ok()
    }

    #[must_use]
    pub fn cancelled(&self) -> bool {
        matches!(self.0.get(), Some(Decision::Cancel))
    }

    pub(super) fn publish(&self) -> bool {
        self.0.set(Decision::Publish).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_of_cancellation_and_review_can_win() {
        let first = DownloadTicket::default();
        let queued = first.clone();
        assert!(first.cancel());
        assert!(!queued.publish());

        let next = DownloadTicket::default();
        assert!(next.publish());
        assert!(!next.cancel());
        assert!(!next.cancelled());
        assert!(!next.publish());
    }
}
