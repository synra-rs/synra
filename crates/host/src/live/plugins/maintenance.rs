//! One deadline on the plugin worker. An idle profile has no dependency on
//! GPUI, a mobile foreground session or incoming audit records.
use std::time::{Duration, Instant};

use async_channel::Receiver;
use async_io::Timer;
use futures_lite::future::{block_on, or};
use synra_core::reading_millis;
use synra_store::{records::AuditRecord, sqlite::now_ms};

use super::{Command, Manager, State};

pub(super) const INTERVAL: Duration = Duration::from_secs(60);

enum Wake {
    Maintenance,
    Command(Option<Command>),
    Audit(AuditRecord),
}

impl Manager {
    pub(super) fn next(
        &mut self,
        state: &State,
        requests: &Receiver<Command>,
        tick: &mut Timer,
    ) -> Option<Command> {
        // Service one bounded audit batch even under sustained command traffic.
        if let Ok(row) = self.audit.pending.try_recv() {
            self.audit.write(&self.db, row);
        }
        loop {
            // Poll the same timer first on every pass. Neither a busy UI nor
            // continuous guest callbacks may postpone the maintenance deadline.
            let wake = block_on(or(
                async {
                    (&mut *tick).await;
                    Wake::Maintenance
                },
                or(async { Wake::Command(requests.recv().await.ok()) }, async {
                    // Trail owns the sender for the worker's lifetime.
                    Wake::Audit(self.audit.pending.recv().await.expect("audit sender"))
                }),
            ));
            match wake {
                Wake::Command(command) => return command,
                Wake::Audit(row) => self.audit.write(&self.db, row),
                Wake::Maintenance => {
                    if state.stop.is_cancelled() {
                        return None;
                    }
                    self.maintain(state, Instant::now(), reading_millis(now_ms()));
                    // Coalesce missed deadlines after sleep or slow guest work.
                    tick.set_after(INTERVAL);
                    return Some(Command::Sweep);
                }
            }
        }
    }

    fn maintain(&mut self, state: &State, now: Instant, guest_ms: u64) -> usize {
        state.attachments.lock().expire_picks(now);
        self.audit.prune_due(&self.db, now);
        // Event delivery may be running a guest. Leave it alone until next time.
        self.runtime
            .as_ref()
            .and_then(|set| set.try_lock())
            .map_or(0, |mut set| set.evict_idle_stateless(guest_ms))
    }
}

#[cfg(test)]
mod tests;
