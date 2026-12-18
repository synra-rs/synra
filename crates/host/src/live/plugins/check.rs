//! Manual and scheduled checks share one metadata request. The plugin worker never waits on HTTP.
mod transport;
pub(super) use transport::{fetch, read, validate};

use anyhow::{Context, Result, ensure};
use synra_registry::RegistrySource;
use synra_store::{PluginUpdateCheck, sqlite::now_ms};

use super::{Command, Host, Manager, PluginKey, UpdateSources};

pub(in crate::live) enum Origin {
    Manual(super::DownloadTicket),
    Scheduled(u64),
}

pub(super) struct Offer {
    pub check: PluginUpdateCheck,
    pub source: RegistrySource,
    pub entry: synra_registry::Version,
}

impl Host {
    /// Run on the caller's background executor, outside the host and plugin locks.
    pub fn check_plugin_update(
        &self,
        key: PluginKey,
        sources: &UpdateSources,
        ticket: super::DownloadTicket,
    ) -> Result<()> {
        let _permit = self.checking.try_lock().context("正在检查更新")?;
        self.check_registry(key, sources, Origin::Manual(ticket))
            .map(drop)
    }

    pub(super) fn check_registry(
        &self,
        key: PluginKey,
        sources: &UpdateSources,
        origin: Origin,
    ) -> Result<Option<Offer>> {
        let baseline = match &origin {
            Origin::Manual(ticket) => {
                ensure!(!ticket.cancelled(), "检查已取消");
                None
            }
            Origin::Scheduled(revision) => Some(*revision),
        };
        let state = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        ensure!(!state.plugins_paused, "安全模式下无法检查更新");
        let library = state.library.lock().clone();
        ensure!(
            baseline.is_none_or(|rev| rev == library.revision),
            "检查已过期"
        );
        let plugin = library
            .find_by_id(key.id.as_str())
            .filter(|p| p.key == key)
            .context("插件已变化")?;
        let order = state.db.lock().begin_plugin_update_check()?;
        // A stalled socket must not keep the profile lease alive after shutdown.
        let interrupted = self.check_cancellation(&state, baseline);
        let cancelled = || match &origin {
            Origin::Manual(ticket) => ticket.cancelled(),
            Origin::Scheduled(_) => interrupted(),
        };
        drop(state);
        let (source, mut document) = read(self, sources, &key.id, Some(&key), None, &cancelled)?;
        ensure!(!cancelled(), "检查已取消或过期");
        let latest = document.latest_upgrade(&plugin.version)?;
        let mut added = Vec::new();
        if let Some(entry) = latest
            && let Some(manifest) = &entry.synra
        {
            ensure!(
                manifest.id == key.id && manifest.version == entry.version,
                "清单与更新版本不符"
            );
            added = manifest
                .capabilities
                .iter()
                .filter(|cap| !plugin.capabilities.iter().any(|old| old.name == cap.cap))
                .map(|cap| cap.cap.clone())
                .collect();
        }
        let check = PluginUpdateCheck {
            plugin_id: key.id.to_string(),
            current_version: plugin.version.clone(),
            registry: sources.raw(),
            checked_at_ms: now_ms(),
            request_order: order,
            available_version: latest.map(|entry| entry.version.clone()),
            added_capabilities: added,
            attempts: 0,
            retry_at_ms: None,
        };
        let (reply, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Checked(
            key,
            Box::new(check.clone()),
            origin,
            reply,
        ))?;
        wait.recv_blocking().context("插件服务已停止")??;
        let Some(version) = &check.available_version else {
            return Ok(None);
        };
        let entry = document
            .versions
            .remove(version)
            .context("来源未提供目标版本")?;
        Ok(Some(Offer {
            check,
            source,
            entry,
        }))
    }
}

impl Manager {
    pub(super) fn record_check(
        &self,
        state: &super::State,
        key: PluginKey,
        check: PluginUpdateCheck,
        origin: Origin,
    ) -> Result<()> {
        if let Origin::Scheduled(revision) = origin {
            ensure!(
                self.pending.is_none()
                    && state.library.lock().revision == revision
                    && synra_core::plugin_updates::configured_policy(&self.db).is_some(),
                "后台检查已过期"
            );
        }
        self.current(key)?;
        // Cancellation and the worker accepting this result are mutually exclusive.
        if let Origin::Manual(ticket) = &origin {
            ensure!(ticket.publish(), "检查已取消或已处理");
        }
        ensure!(
            self.db.save_plugin_update_check(&check)?,
            "来源、插件或检查结果已变化"
        );
        if matches!(origin, Origin::Scheduled(_)) {
            // No management command ran since the baseline. Only this ordered
            // check changed. Avoid reopening every manifest for each plugin.
            let mut library = state.library.lock().clone();
            let next = std::sync::Arc::make_mut(&mut library);
            let status = super::UpdateStatus::from(check);
            match next
                .checks
                .binary_search_by(|item| item.plugin_id.cmp(&status.plugin_id))
            {
                Ok(index) => next.checks[index] = status,
                Err(index) => next.checks.insert(index, status),
            }
            next.revision += 1;
            *state.library.lock() = library;
            let _ = state.dirty.try_send(());
        } else {
            super::publish(state, self.catalog(state.renderer()));
        }
        Ok(())
    }
}
