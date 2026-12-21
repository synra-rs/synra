//! Retry only a local, payload-free invalidation that Core never admitted.
//! The original device comparison survives read failures and queue pressure.
use std::time::{Duration, Instant};

use async_io::Timer;
use futures_lite::future::{block_on, or};
use synra_core::plugin_events::EVENT_TTL;
use synra_protocol::ErrorCode;

use super::{Arc, DeviceId, Event, Receiver, Snapshot, State};
#[cfg(test)]
use std::sync::atomic::Ordering;

#[derive(Default)]
pub(super) struct DeviceNotices {
    baseline: Option<Arc<Snapshot>>,
    retry: Option<Retry>,
}

struct Retry {
    local: DeviceId,
    due: Instant,
    expires: Instant,
    delay: Duration,
}

impl Retry {
    fn new(local: DeviceId, now: Instant) -> Self {
        let delay = Duration::from_millis(100);
        Self {
            local,
            due: now + delay,
            expires: now + EVENT_TTL,
            delay,
        }
    }

    fn advance(mut self, now: Instant) -> Option<Self> {
        self.delay = (self.delay * 2).min(Duration::from_secs(1));
        self.due = now + self.delay;
        (self.due < self.expires).then_some(self)
    }
}

impl DeviceNotices {
    pub(super) fn compare(
        &mut self,
        state: &State,
        previous: Arc<Snapshot>,
        next: &Snapshot,
    ) -> bool {
        let baseline = self.baseline.take().unwrap_or(previous);
        if !state.events.watches_devices() {
            self.retry = None;
            return false;
        }
        if next.devices_unavailable() {
            self.baseline = Some(baseline);
            self.retry = None;
            return false;
        }
        if baseline.visible_targets().eq(next.visible_targets()) {
            self.retry = None;
            return false;
        }
        self.baseline = Some(baseline);
        // Additional public changes collapse into the same pending hint.
        // A continuous stream of device reads must not starve a due retry.
        self.retry
            .as_ref()
            .is_none_or(|retry| Instant::now() >= retry.due)
    }

    pub(super) fn notify(&mut self, state: &State, local: DeviceId) {
        let retry = self.retry.take();
        let now = Instant::now();
        if retry.as_ref().is_some_and(|pending| now >= pending.expires) {
            return;
        }
        match admit(state, local) {
            Ok(()) => self.baseline = None,
            Err(code) => {
                if retry.is_none() {
                    state.journal.record(Event::DeviceEvent);
                    tracing::warn!(code = code.as_str(), "device change notification refused");
                }
                if code == ErrorCode::RateLimited {
                    self.retry = match retry {
                        None => Some(Retry::new(local, now)),
                        Some(pending) => pending.advance(now),
                    };
                }
            }
        }
    }

    /// Normal traffic only waits on the existing channel. A retry does not
    /// re-read SQLite, bump a snapshot revision or wake any UI subscriber.
    pub(super) fn wait(&mut self, state: &State, changes: &Receiver<()>) -> bool {
        loop {
            if state.approval.expire() {
                return true;
            }
            let deadline = self
                .retry
                .as_ref()
                .map(|r| r.due)
                .into_iter()
                .chain(state.approval.deadline())
                .min();
            let Some(deadline) = deadline else {
                return changes.recv_blocking().is_ok();
            };
            if let Some(ready) = block_on(or(
                async {
                    Timer::at(deadline).await;
                    None
                },
                async { Some(changes.recv().await.is_ok()) },
            )) {
                return ready;
            }
            if state.stop.is_cancelled() {
                return false;
            }
            if state.signals.pending() {
                // Read the authoritative state before deciding whether to retry.
                return changes.recv_blocking().is_ok();
            }
            if let Some(retry) = self.retry.as_ref()
                && Instant::now() >= retry.due
            {
                self.notify(state, retry.local);
            }
        }
    }
}

fn admit(state: &State, local: DeviceId) -> Result<(), ErrorCode> {
    #[cfg(test)]
    if let Some(sim) = &state.simulation
        && sim.reject_device_notice.swap(false, Ordering::AcqRel)
    {
        return Err(ErrorCode::RateLimited);
    }
    state
        .events
        .notify_devices_changed(local)
        .map_err(|error| error.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_are_bounded_by_the_first_refusal_even_after_sleep() {
        let now = Instant::now();
        let mut retry = Retry::new(DeviceId::new(), now);
        assert!(retry.advance(now + EVENT_TTL).is_none());
        retry = Retry::new(DeviceId::new(), now);
        let mut attempts = 1;
        loop {
            let due = retry.due;
            let Some(next) = retry.advance(due) else {
                break;
            };
            assert!(next.due < now + EVENT_TTL);
            attempts += 1;
            retry = next;
        }
        assert_eq!(attempts, 7);
    }
}
