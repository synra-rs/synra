//! Each manual scan temporarily increases the existing discovery worker's frequency.
use super::{Event, Host, State};
use crate::RequestId;
use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Instant,
};
use synra_protocol::limits::SCAN_PASSIVE;
use synra_store::sqlite::now_ms;

#[derive(Default)]
pub(super) struct Scan {
    /// Core checks this wall-clock deadline immediately before broadcasting.
    pub(super) deadline: Arc<AtomicI64>,
    active: Mutex<Option<(RequestId, Instant)>>,
}

impl Scan {
    pub(super) fn current(&self) -> Option<RequestId> {
        self.active.lock().map(|(id, _)| id)
    }
}

impl Host {
    /// Retry local projection without broadcasting or changing the current scan.
    pub fn retry_devices(&self) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        state.invalidate();
        Ok(())
    }

    /// A second explicit scan replaces the previous burst, sharing its worker.
    pub fn scan(&self) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        let mut active = state.scan.active.lock();
        *active = Some((RequestId::new(), Instant::now()));
        state.scan.deadline.store(
            now_ms().saturating_add(SCAN_PASSIVE.as_millis() as i64),
            Ordering::Relaxed,
        );
        state.report(Event::Scan);
        Ok(())
    }

    pub fn cancel_scan(&self, request: RequestId) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        let mut active = state.scan.active.lock();
        ensure!(
            active.is_some_and(|(id, _)| id == request),
            "扫描请求已失效"
        );
        *active = None;
        state.scan.deadline.store(0, Ordering::Relaxed);
        state.report(Event::ScanCancelled);
        Ok(())
    }
}

impl State {
    /// The discovery worker samples the clock before taking its socket and kernel locks.
    /// Expire even on a quiet LAN. A backwards clock change must not prolong a scan.
    pub(super) fn discovery_tick(&self) -> i64 {
        let now = now_ms();
        if self.scan.deadline.load(Ordering::Relaxed) == 0 {
            return now;
        }
        let Some((id, started)) = *self.scan.active.lock() else {
            return now;
        };
        if started.elapsed() >= SCAN_PASSIVE || now >= self.scan.deadline.load(Ordering::Relaxed) {
            let failed = self.discovery.lock().broadcasts_failed_since(started);
            self.finish_scan(id, failed);
        }
        now
    }

    // A cancel or replacement may race with reading the discovery worker's result.
    pub(super) fn finish_scan(&self, id: RequestId, failed: bool) {
        let mut active = self.scan.active.lock();
        if active.is_none_or(|(current, _)| current != id) {
            return;
        }
        *active = None;
        self.scan.deadline.store(0, Ordering::Relaxed);
        let outcome = if failed {
            Event::ScanFailed
        } else {
            Event::ScanFinished
        };
        self.journal.record(outcome);
        // Do not replace a more recent notice such as a pairing outcome.
        let mut notice = self.notice.lock();
        if *notice == Some(Event::Scan) {
            *notice = Some(outcome);
        }
        self.signals.status();
    }
}
