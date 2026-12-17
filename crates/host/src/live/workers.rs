use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread::{Builder, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Result, bail, ensure};

#[derive(Default)]
pub(super) struct Workers(Vec<Worker>);

struct Worker {
    name: &'static str,
    thread: JoinHandle<()>,
    stopped: Receiver<()>,
}

impl Workers {
    pub(super) fn spawn(
        &mut self,
        name: &'static str,
        work: impl FnOnce() + Send + 'static,
    ) -> Result<()> {
        self.spawn_limited(name, 1, work)
    }

    pub(super) fn spawn_limited(
        &mut self,
        name: &'static str,
        limit: usize,
        work: impl FnOnce() + Send + 'static,
    ) -> Result<()> {
        // Reap short-lived dials before accepting another. Persistent services
        // only exit during shutdown, or when their underlying transport fails.
        let mut i = 0;
        while i < self.0.len() {
            if self.0[i].thread.is_finished() {
                let worker = self.0.swap_remove(i);
                worker.finish()?;
            } else {
                i += 1;
            }
        }
        ensure!(
            self.0.iter().filter(|worker| worker.name == name).count() < limit,
            "任务尚未结束，请稍后再试"
        );
        let (done, stopped) = mpsc::channel();
        let thread = Builder::new()
            .name(format!("synra-{name}"))
            .spawn(move || {
                work();
                drop(done);
            })?;
        self.0.push(Worker {
            name,
            thread,
            stopped,
        });
        Ok(())
    }

    pub(super) fn join(&mut self, timeout: Duration) -> Result<()> {
        let started = Instant::now();
        while let Some(worker) = self.0.last() {
            let left = timeout.saturating_sub(started.elapsed());
            if worker.stopped.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
                bail!("等待 {} 停止超时", worker.name);
            }
            if let Some(worker) = self.0.pop() {
                worker.finish()?;
            }
        }
        Ok(())
    }
}

impl Worker {
    fn finish(self) -> Result<()> {
        ensure!(
            self.thread.join().is_ok(),
            "后台任务 {} 异常退出",
            self.name
        );
        Ok(())
    }
}
