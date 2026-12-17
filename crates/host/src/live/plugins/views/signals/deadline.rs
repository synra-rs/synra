//! One pending read per page. Only the existing observer drives the timer.
//! A normal state change can interrupt wait() without losing the deadline.
use async_channel::{Receiver, Sender};
use async_io::Timer;
use futures_lite::future;
use parking_lot::Mutex;
use std::time::Duration;
use synra_plugin_host::host_calls::monotonic_ms;

pub(super) struct Deadline {
    at: Mutex<Option<u64>>,
    rearm: Sender<()>,
    changes: Receiver<()>,
}

impl Deadline {
    pub(super) fn new() -> Self {
        let (rearm, changes) = async_channel::bounded(1);
        Self {
            at: Mutex::new(None),
            rearm,
            changes,
        }
    }

    pub(super) fn set(&self, at: u64) -> anyhow::Result<()> {
        anyhow::ensure!(
            at.saturating_sub(monotonic_ms()) <= 60_000,
            "页面刷新期限超过 60 秒"
        );
        *self.at.lock() = Some(at);
        let _ = self.rearm.try_send(());
        Ok(())
    }

    pub(super) async fn wait(&self) {
        loop {
            let _ = self.changes.try_recv();
            let remaining = {
                let mut deadline = self.at.lock();
                match *deadline {
                    Some(at) => {
                        let left = at.saturating_sub(monotonic_ms());
                        if left == 0 {
                            *deadline = None;
                            return;
                        }
                        Some(Duration::from_millis(left))
                    }
                    None => None,
                }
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
