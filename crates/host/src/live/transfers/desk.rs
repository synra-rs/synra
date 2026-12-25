mod decision;

use std::collections::VecDeque;

use parking_lot::{Condvar, Mutex};
use synra_core::supervisor::Cancellation;

use super::{Alerts, DeviceId, RequestId, Transfer, TransferAction, TransferState};
use anyhow::Result;
use std::{sync::Arc, time::Instant};

const RECENT: usize = 32;
use super::MAX_INCOMING;

struct Entry {
    row: Transfer,
    socket: Cancellation,
    inspect: bool,
    approved: bool,
}

struct Ledger {
    alerts: Alerts,
    active: Vec<Entry>,
    recent: VecDeque<Transfer>,
}

pub(crate) struct Desk {
    ledger: Mutex<Ledger>,
    changed: Condvar,
    dirty: async_channel::Sender<()>,
}

impl Desk {
    pub(in crate::live) fn new(dirty: async_channel::Sender<()>, alerts: Alerts) -> Self {
        Self {
            ledger: Mutex::new(Ledger {
                alerts,
                active: Vec::new(),
                recent: VecDeque::new(),
            }),
            changed: Condvar::new(),
            dirty,
        }
    }

    fn notify(&self) {
        let _ = self.dirty.try_send(());
    }

    pub(in crate::live) fn snapshot(&self) -> Arc<[Transfer]> {
        self.view().0
    }

    pub(super) fn set_alerts(&self, enabled: bool) {
        self.ledger.lock().alerts.set(enabled);
        self.notify();
    }

    pub(in crate::live) fn view(&self) -> (Arc<[Transfer]>, Alerts) {
        let ledger = self.ledger.lock();
        let rows = ledger
            .active
            .iter()
            .map(|e| &e.row)
            .chain(ledger.recent.iter())
            .cloned()
            .collect();
        (rows, ledger.alerts)
    }

    pub(super) fn peer(&self, id: RequestId) -> Option<DeviceId> {
        self.ledger
            .lock()
            .active
            .iter()
            .find(|e| e.row.id == id)
            .map(|e| e.row.peer)
    }

    pub(super) fn register(&self, row: Transfer, socket: Cancellation) -> bool {
        let mut ledger = self.ledger.lock();
        if ledger.active.len() >= MAX_INCOMING
            || ledger
                .active
                .iter()
                .any(|e| e.row.remote == row.remote && e.row.peer == row.peer)
        {
            return false;
        }
        ledger.active.push(Entry {
            row,
            socket,
            inspect: false,
            approved: false,
        });
        drop(ledger);
        self.notify();
        true
    }

    /// Consume exactly one live request. No listener or ordinary Accept action
    /// can move a request into Receiving.
    pub(super) fn bind_response(
        &self,
        id: RequestId,
        peer: DeviceId,
        remote: synra_protocol::TransferId,
        name: Arc<str>,
        total: u64,
    ) -> Result<()> {
        let mut ledger = self.ledger.lock();
        anyhow::ensure!(
            !ledger
                .active
                .iter()
                .any(|e| e.row.peer == peer && e.row.remote == remote)
        );
        let entry = ledger
            .active
            .iter_mut()
            .find(|e| e.row.id == id)
            .ok_or_else(|| anyhow::anyhow!("请求已失效"))?;
        let row = &mut entry.row;
        anyhow::ensure!(
            row.status == TransferState::Requesting
                && row.peer == peer
                && row.requested_by().is_some()
                && !entry.socket.is_cancelled()
        );
        if Instant::now() >= row.deadline {
            row.status = TransferState::Expired;
            anyhow::bail!("获取超时");
        }
        row.remote = remote;
        row.file_name = name;
        row.total = total;
        row.status = TransferState::Receiving;
        drop(ledger);
        self.notify();
        Ok(())
    }

    pub(super) fn wait(
        &self,
        id: RequestId,
        mut interactive: Option<&mut synra_core::listener::IncomingTransfer>,
    ) -> bool {
        let mut ledger = self.ledger.lock();
        while let Some(entry) = ledger.active.iter_mut().find(|entry| entry.row.id == id) {
            if entry.row.status != TransferState::Pending {
                return entry.row.status == TransferState::Receiving;
            }
            let remaining = entry.row.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                entry.row.status = TransferState::Expired;
                return false;
            }
            if let Some(file) = interactive.as_mut() {
                // The waiting socket can close before a user makes a decision.
                // Keep all socket waits outside the transfer ledger.
                drop(ledger);
                let waiting = file.sender_waiting();
                ledger = self.ledger.lock();
                if !waiting {
                    if let Some(entry) = ledger.active.iter_mut().find(|entry| entry.row.id == id)
                        && entry.row.status.active()
                    {
                        entry.row.status = TransferState::Cancelling;
                    }
                    return false;
                }
            } else {
                self.changed.wait_for(&mut ledger, remaining);
            }
        }
        false
    }

    pub(in crate::live) fn interrupt(&self, peer: Option<DeviceId>) {
        self.stop_matching(|row| peer.is_none_or(|peer| row.peer == peer));
    }

    pub(in crate::live) fn retire_stale(&self, catalog: &crate::PluginLibrary) {
        self.stop_matching(|row| {
            row.file.as_ref().is_some_and(|file| {
                catalog
                    .find_by_id(file.owner.id.as_str())
                    .is_none_or(|card| !card.active || card.key != file.owner)
            })
        });
    }

    fn stop_matching(&self, matches: impl Fn(&Transfer) -> bool) {
        let mut changed = false;
        for entry in &mut self.ledger.lock().active {
            if matches(&entry.row)
                && entry.row.status.active()
                && (entry.row.file.is_none() || !entry.approved)
            {
                changed = true;
                entry.row.status = TransferState::Cancelling;
                entry.socket.cancel();
            }
        }
        if changed {
            self.changed.notify_all();
            self.notify();
        }
    }

    pub(in crate::live) fn installation(
        &self,
        id: RequestId,
    ) -> Result<Option<(super::IncomingBundle, u64)>> {
        let ledger = self.ledger.lock();
        let entry = ledger
            .active
            .iter()
            .find(|e| e.row.id == id && e.row.status == TransferState::Receiving)
            .ok_or_else(|| anyhow::anyhow!("接收已取消"))?;
        if !entry.inspect {
            return Ok(None);
        }
        let offer = entry
            .row
            .bundle
            .clone()
            .ok_or_else(|| anyhow::anyhow!("缺少插件信息"))?;
        Ok(Some((offer, entry.row.total)))
    }

    /// Serialize the last cancellation check and the visibility change.
    /// The caller already holds the database lock, as in admission and unpair.
    pub(super) fn commit_file(
        &self,
        id: RequestId,
        publish: impl FnOnce() -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let mut ledger = self.ledger.lock();
        let entry = ledger
            .active
            .iter_mut()
            .find(|entry| {
                entry.row.id == id
                    && entry.row.status == TransferState::Receiving
                    && !entry.socket.is_cancelled()
            })
            .ok_or(std::io::ErrorKind::Interrupted)?;
        publish()?;
        entry.approved = true;
        Ok(())
    }

    pub(super) fn progress(&self, id: RequestId, bytes: u64) {
        let mut ledger = self.ledger.lock();
        if let Some(entry) = ledger.active.iter_mut().find(|e| e.row.id == id) {
            entry.row.received = bytes;
        }
        drop(ledger);
        self.notify();
    }

    pub(super) fn finish(
        &self,
        id: RequestId,
        result: Option<Result<std::path::PathBuf>>,
    ) -> Option<TransferState> {
        use TransferState::*;
        let mut ledger = self.ledger.lock();
        let index = ledger.active.iter().position(|e| e.row.id == id)?;
        let mut row = ledger.active.remove(index).row;
        // A published file wins a race with a late local cancellation.
        row.status = match (row.status, result) {
            (_, Some(Ok(path))) => {
                row.saved_path = Some(Arc::from(path));
                row.received = row.total;
                Received
            }
            (Cancelling, _) => Cancelled,
            (Requesting, _) if Instant::now() >= row.deadline => Expired,
            (InvalidPackage, _) => InvalidPackage,
            (InstallFailed, _) => InstallFailed,
            (Declined, _) => Declined,
            (Expired, _) => Expired,
            (_, Some(Err(error))) => super::receive::failure(&error),
            (_, None) => Failed,
        };
        row.finished = Some(Instant::now());
        row.review = None;
        let status = row.status;
        ledger.alerts.finished(&row);
        ledger.recent.push_front(row);
        ledger.recent.truncate(RECENT);
        drop(ledger);
        self.notify();
        Some(status)
    }
}
