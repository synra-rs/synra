//! The latest ordinary receipt survives coalesced snapshots without retaining
//! any filename or creating another queue of per-file UI work.
use super::{Host, RequestId, Transfer, TransferState};
use crate::Snapshot;
use anyhow::{Context, Result, ensure};
use synra_store::{ConfigRow, sqlite::now_ms};

const KEY: &str = "transfers.notifyOnReceive";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::live) struct Alerts {
    enabled: bool,
    latest: Option<RequestId>,
}

impl Alerts {
    pub(in crate::live) fn load(rows: &[ConfigRow]) -> Self {
        let enabled = rows
            .iter()
            .find(|row| row.key == KEY)
            .and_then(|row| serde_json::from_str(&row.value).ok())
            .unwrap_or(true);
        Self {
            enabled,
            latest: None,
        }
    }

    pub(super) fn set(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.latest = None;
        }
    }

    pub(super) fn finished(&mut self, row: &Transfer) {
        if self.enabled
            && row.status == TransferState::Received
            && !row.is_plugin()
            && row.requested_by().is_none()
        {
            self.latest = Some(row.id);
        }
    }
}

impl Host {
    /// Persist on the caller's worker before publishing a change. Never hold
    /// the transfer ledger across SQLite I/O.
    pub fn set_notify_on_receive(&self, enabled: bool) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        state.db.lock().set_config(KEY, &enabled.into(), now_ms())?;
        state.transfers.set_alerts(enabled);
        Ok(())
    }
}

impl Snapshot {
    pub fn notify_on_receive(&self) -> bool {
        self.alerts.enabled
    }

    /// A new host or a new subscriber starts with a silent baseline.
    pub fn has_new_receipt_since(&self, previous: &Self) -> bool {
        self.epoch == previous.epoch
            && self.revision > previous.revision
            && self.alerts.latest.is_some()
            && self.alerts.latest != previous.alerts.latest
    }
}
