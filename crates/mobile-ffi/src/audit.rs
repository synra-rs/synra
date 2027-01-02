//! Project one bounded page on demand. Never publish a whole trail in Home.
use super::{ExtensionKey, MobileError, MobileHost};
use std::sync::Arc;
use synra_host::{ActivityBookmark, AuditOutcome, PluginAction, PluginActivity};

#[derive(uniffi::Enum, Debug, PartialEq)]
pub enum AuditDecision {
    Allowed,
    Denied,
    QuotaExceeded,
    RateLimited,
    Failed,
    Unknown,
}

impl From<Option<AuditOutcome>> for AuditDecision {
    fn from(value: Option<AuditOutcome>) -> Self {
        match value {
            Some(AuditOutcome::Allowed) => Self::Allowed,
            Some(AuditOutcome::Denied) => Self::Denied,
            Some(AuditOutcome::QuotaExceeded) => Self::QuotaExceeded,
            Some(AuditOutcome::RateLimited) => Self::RateLimited,
            Some(AuditOutcome::Failed) => Self::Failed,
            _ => Self::Unknown,
        }
    }
}

#[derive(uniffi::Record)]
pub struct AuditItem {
    pub at_ms: i64,
    pub elapsed_ms: Option<i64>,
    pub capability: String,
    pub decision: AuditDecision,
}

#[derive(uniffi::Record)]
pub struct RuntimeLimits {
    pub memory_bytes: u64,
    pub timeout_ms: u64,
    pub host_calls_per_second: u32,
    pub admitted: u64,
    pub refused: u64,
}

/// Opaque cursor scoped to one installation and host session. Each panel
/// can keep its own continuation without sharing mutable pagination state.
#[derive(uniffi::Object)]
pub struct AuditContinuation {
    key: ExtensionKey,
    bookmark: ActivityBookmark,
}

#[derive(uniffi::Record)]
pub struct AuditPage {
    pub next: Option<Arc<AuditContinuation>>,
    pub items: Vec<AuditItem>,
    pub limits: Option<RuntimeLimits>,
    pub page: u32,
    pub more: bool,
    pub incomplete: bool,
}

impl AuditPage {
    fn project(report: PluginActivity, key: ExtensionKey) -> Self {
        Self {
            next: report
                .next
                .map(|bookmark| Arc::new(AuditContinuation { key, bookmark })),
            items: report
                .rows
                .into_iter()
                .map(|entry| AuditItem {
                    at_ms: (entry.at.unix_timestamp_nanos() / 1_000_000) as i64,
                    elapsed_ms: entry.elapsed_ms,
                    capability: entry.capability,
                    decision: entry.outcome.into(),
                })
                .collect(),
            limits: report.quota.map(|stats| RuntimeLimits {
                memory_bytes: stats.quota.max_memory_bytes,
                timeout_ms: stats.quota.call_timeout_ms,
                host_calls_per_second: stats.quota.host_calls_per_sec,
                admitted: stats.admitted,
                refused: stats.refused,
            }),
            page: report.page,
            more: report.more,
            incomplete: report.incomplete,
        }
    }
}

#[uniffi::export]
impl MobileHost {
    /// Start at zero and follow `next`. Page numbers remain available for direct jumps.
    pub fn plugin_audit(&self, key: ExtensionKey, page: u32) -> Result<AuditPage, MobileError> {
        self.host
            .plugin_activity(self.resolve(&key)?, page)
            .map(|report| AuditPage::project(report, key))
            .map_err(|_| MobileError::Unavailable)
    }

    pub fn plugin_audit_after(
        &self,
        cursor: Arc<AuditContinuation>,
    ) -> Result<AuditPage, MobileError> {
        self.resolve(&cursor.key)?;
        self.host
            .plugin_activity_after(cursor.bookmark.clone())
            .map(|report| AuditPage::project(report, cursor.key.clone()))
            .map_err(|_| MobileError::Unavailable)
    }

    pub fn clear_plugin_audit(&self, key: ExtensionKey) -> Result<AuditPage, MobileError> {
        self.host
            .clear_plugin_activity(self.resolve(&key)?)
            .map(|report| AuditPage::project(report, key))
            .map_err(|_| MobileError::Unavailable)
    }

    pub fn set_audit_retention(
        &self,
        epoch: String,
        baseline: Option<u32>,
        days: u32,
    ) -> Result<(), MobileError> {
        let state = self.host.snapshot();
        if state.epoch.to_string() != epoch
            || !state.plugins.ready
            || state.plugins.audit_days != baseline
        {
            return Err(MobileError::Stale);
        }
        self.host
            .manage_plugin(PluginAction::AuditRetention { baseline, days })
            .map_err(|_| MobileError::Unavailable)
    }
}
