//! The capability gate calls its sink under the runtime lock. Only enqueue there.
//! The plugin worker serializes SQLite writes, inspection and per-plugin erasure.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use synra_observe::audit::{AuditEntry, Retention};
use synra_plugin_host::quota::QuotaReport;
use synra_store::{SynraDb, records::AuditRecord, sqlite::now_ms};

use super::{Command, Host, Manager, PluginKey};
use crate::diagnostics::{Event, Journal};
pub use synra_observe::audit::AuditOutcome;

mod retention;
pub use retention::MAX_AUDIT_DAYS;

const CAPACITY: usize = 1024;
const PAGE: u32 = 12;

#[cfg(test)]
mod tests;

pub struct AuditRow {
    pub at: time::OffsetDateTime,
    pub capability: String,
    pub outcome: Option<AuditOutcome>,
    pub elapsed_ms: Option<i64>,
}

pub struct PluginActivity {
    pub quota: Option<QuotaReport>,
    pub rows: Vec<AuditRow>,
    pub page: u32,
    pub more: bool,
    pub days: Option<u32>,
    pub incomplete: bool,
}

pub(crate) enum Query {
    Page(u32),
    Clear,
}

impl Host {
    pub fn plugin_activity(&self, key: PluginKey, page: u32) -> Result<PluginActivity> {
        self.query_activity(key, Query::Page(page))
    }

    /// Only after explicit confirmation. A stale key cannot clear a reinstallation.
    pub fn clear_plugin_activity(&self, key: PluginKey) -> Result<PluginActivity> {
        self.query_activity(key, Query::Clear)
    }

    fn query_activity(&self, key: PluginKey, query: Query) -> Result<PluginActivity> {
        let (tx, rx) = async_channel::bounded(1);
        self.request_plugin(Command::Activity(key, query, tx))?;
        rx.recv_blocking().context("插件服务已停止")?
    }
}

#[derive(Clone)]
struct Status {
    incomplete: Arc<AtomicBool>,
    journal: Journal,
}

impl Status {
    fn lost(&self) {
        if !self.incomplete.swap(true, Ordering::Relaxed) {
            self.journal.record(Event::AuditLost);
        }
    }
}

pub(super) struct Trail {
    input: Sender<AuditRecord>,
    pending: Receiver<AuditRecord>,
    status: Status,
    pub(super) days: Option<u32>,
    last_sweep: Instant,
}

impl Trail {
    pub fn new(db: &SynraDb, journal: Journal) -> Self {
        let (input, pending) = async_channel::bounded(CAPACITY);
        let status = Status {
            incomplete: Arc::default(),
            journal,
        };
        let mut trail = Self {
            input,
            pending,
            status,
            days: retention::read_days(db).unwrap_or_default(),
            last_sweep: Instant::now(),
        };
        trail.prune(db);
        trail
    }

    pub fn sink(&self) -> Arc<dyn Fn(&AuditEntry) + Send + Sync> {
        let input = self.input.clone();
        let status = self.status.clone();
        Arc::new(move |entry| {
            let row = AuditRecord {
                plugin_id: entry.plugin.as_str().to_owned(),
                capability: entry.capability.to_string(),
                outcome: entry.outcome.as_str().to_owned(),
                at_ms: entry.at_ms,
                elapsed_ms: entry
                    .elapsed_ms
                    .map(|n| i64::try_from(n).unwrap_or(i64::MAX)),
                trace_id: None,
            };
            if input.try_send(row).is_err() {
                status.lost();
            }
        })
    }

    fn write(&self, db: &SynraDb, row: AuditRecord) {
        if db.record_audit(&row).is_err() {
            self.status.lost();
        }
    }

    pub fn flush(&self, db: &SynraDb) {
        // Bound each pass even if other event producers are still running.
        for _ in 0..self.pending.len() {
            if let Ok(row) = self.pending.try_recv() {
                self.write(db, row);
            }
        }
    }

    pub fn next(&mut self, db: &SynraDb, requests: &Receiver<Command>) -> Option<Command> {
        // A stream of UI requests must not starve the audit writer.
        if let Ok(row) = self.pending.try_recv() {
            self.write(db, row);
        }
        loop {
            if self.last_sweep.elapsed() >= Duration::from_secs(3600) {
                self.prune(db);
            }
            // Event callbacks can produce audit records with no UI command pending.
            let mut incoming = None;
            let command = futures_lite::future::block_on(futures_lite::future::or(
                async { requests.recv().await.ok() },
                async {
                    incoming = self.pending.recv().await.ok();
                    None
                },
            ));
            match incoming {
                Some(row) => self.write(db, row),
                None => return command,
            }
        }
    }
}

impl Manager {
    pub(super) fn activity(&mut self, key: PluginKey, query: Query) -> Result<PluginActivity> {
        let (id, _, _) = self.current(key)?;
        self.audit.flush(&self.db);
        let page = match query {
            Query::Page(n) => n,
            Query::Clear => {
                self.db.forget_audit_for(id.as_str())?;
                if let Some(runtime) = &self.runtime {
                    runtime.lock().clear_audit(&id);
                }
                0
            }
        };
        let offset = page.checked_mul(PAGE).context("审计页码无效")?;
        let mut records = self.db.audit_trail_for(id.as_str(), offset, PAGE + 1)?;
        ensure!(page == 0 || !records.is_empty(), "审计记录已变化");
        let more = records.len() > PAGE as usize;
        records.truncate(PAGE as usize);
        let rows = records
            .into_iter()
            .map(|entry| {
                Ok(AuditRow {
                    at: time::OffsetDateTime::from_unix_timestamp_nanos(
                        i128::from(entry.at_ms) * 1_000_000,
                    )?,
                    capability: entry.capability,
                    outcome: AuditOutcome::from_stable_name(&entry.outcome),
                    elapsed_ms: entry.elapsed_ms,
                })
            })
            .collect::<Result<_>>()?;
        Ok(PluginActivity {
            quota: self
                .runtime
                .as_ref()
                .and_then(|set| set.lock().report_of(id.as_str())),
            page,
            rows,
            more,
            days: self.audit.days,
            incomplete: self.audit.status.incomplete.load(Ordering::Relaxed),
        })
    }
}
