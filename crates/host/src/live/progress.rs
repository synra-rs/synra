//! Rate-limit transfer notifications and periodic binding checks. Cancellation
//! and final publication are always handled outside this gate.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Interval(Cell<Option<Instant>>);

impl Interval {
    /// Start after a notification or validation has already been sent.
    pub(super) fn after_first() -> Self {
        Self(Cell::new(Some(Instant::now())))
    }

    pub(super) fn ready(&self) -> bool {
        self.at(Instant::now())
    }

    fn at(&self, now: Instant) -> bool {
        if self
            .0
            .get()
            .is_some_and(|last| now.duration_since(last) < INTERVAL)
        {
            return false;
        }
        self.0.set(Some(now));
        true
    }
}

#[test]
fn publishes_immediately_then_once_per_interval_without_catching_up() {
    let start = Instant::now();
    let interval = Interval::default();
    assert!(interval.at(start));
    assert!(!interval.at(start + INTERVAL / 2));
    assert!(interval.at(start + INTERVAL));
    assert!(interval.at(start + INTERVAL * 5));
    assert!(!interval.at(start + INTERVAL * 5));
}
