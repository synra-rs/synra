//! One timer per page. Concurrent actions can supply multiple deadlines.
//! A normal state change can interrupt wait() without losing the deadline.
use async_channel::{Receiver, Sender};
use async_io::Timer;
use futures_lite::future;
use parking_lot::Mutex;
use std::time::Duration;
use synra_plugin_host::host_calls::monotonic_ms;

pub(super) struct Deadline {
    at: Mutex<Vec<u64>>,
    rearm: Sender<()>,
    changes: Receiver<()>,
}

impl Deadline {
    pub(super) fn new() -> Self {
        let (rearm, changes) = async_channel::bounded(1);
        Self {
            at: Mutex::default(),
            rearm,
            changes,
        }
    }

    pub(super) fn set(&self, deadlines: &[u64]) -> anyhow::Result<()> {
        let now = monotonic_ms();
        anyhow::ensure!(
            deadlines.len() <= synra_plugin_api::view::MAX_REFRESH_TIMES
                && deadlines.iter().all(|&at| at.saturating_sub(now) <= 60_000),
            "页面刷新期限超过 60 秒或数量过多"
        );
        let mut times = deadlines.to_vec();
        times.sort_unstable_by(|a, b| b.cmp(a));
        times.dedup();
        *self.at.lock() = times;
        let _ = self.rearm.try_send(());
        Ok(())
    }

    pub(super) async fn wait(&self) {
        loop {
            let _ = self.changes.try_recv();
            let remaining = {
                let mut times = self.at.lock();
                let now = monotonic_ms();
                if times.last().is_some_and(|&at| at <= now) {
                    times.retain(|&at| at > now);
                    return;
                }
                times.last().map(|at| Duration::from_millis(at - now))
            };
            let changed = async {
                let _ = self.changes.recv().await;
            };
            if let Some(delay) = remaining {
                future::or(changed, async {
                    Timer::after(delay).await;
                })
                .await;
            } else {
                changed.await;
            }
        }
    }
}
