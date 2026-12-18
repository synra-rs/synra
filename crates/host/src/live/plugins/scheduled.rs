//! A background pass runs outside the lifecycle worker. Only the worker
//! publishes checks and swaps instances. Manual registry requests take priority.
mod replacement;
pub(in crate::live) use replacement::Replacement;

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result, ensure};
use synra_core::plugin_updates::{self, automatic_check_is_current};
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

use super::{
    Command, Host, KeyDecision, PluginKey, State, UpdatePolicy, check::Offer, download::Archive,
    packages,
};

fn find_card<'a>(library: &'a super::PluginLibrary, id: &str) -> Option<&'a super::PluginCard> {
    let index = library
        .installed
        .binary_search_by(|p| p.key.id.as_str().cmp(id))
        .ok()?;
    library.installed.get(index)
}

impl Host {
    pub const UPDATE_INTERVAL: Duration = plugin_updates::POLL_INTERVAL;

    /// Call from a background executor once the first catalog is ready, then
    /// every UPDATE_INTERVAL. A second window cannot start a concurrent pass.
    pub fn poll_plugin_updates(&self) -> Result<()> {
        let Some(_pass) = self.scheduled.try_lock() else {
            return Ok(());
        };
        let state = self.registry_state()?;
        let initial = state.library.lock().clone();
        let Some(policy) = initial.policy else {
            return Ok(());
        };
        if state.plugins_paused
            || !initial.ready
            || initial.installed.is_empty()
            || initial.review.is_some()
            || !initial.sources.text().is_some_and(|s| !s.is_empty())
            || self.checking.is_locked()
        {
            return Ok(());
        }
        let due = plugin_updates::due_plugins(&state.db.lock(), now_ms())?;
        let journal = state.journal.clone();
        drop(state);
        for id in due {
            if self.checking.is_locked() {
                break;
            }
            let current = self.registry_state()?.library.lock().clone();
            if !current.ready
                || current.policy != Some(policy)
                || current.sources != initial.sources
                || current.review.is_some()
            {
                break;
            }
            // Both catalog slices follow the store's ascending ID order.
            let Some(card) = find_card(&current, &id) else {
                continue;
            };
            let order = |lib: &super::PluginLibrary| {
                lib.checks
                    .binary_search_by(|c| c.plugin_id.cmp(&id))
                    .ok()
                    .map(|i| lib.checks[i].order)
            };
            if order(&initial) != order(&current)
                || find_card(&initial, &id).is_none_or(|p| p.key != card.key)
            {
                continue;
            }
            let offer = match self.check_registry(
                card.key.clone(),
                &current.sources,
                Some(current.revision),
            ) {
                Ok(Some(offer)) => offer,
                Ok(None) => continue,
                Err(_) => {
                    if !self.interrupted(current.revision) {
                        journal.record(super::super::Event::PluginFailed);
                    }
                    continue;
                }
            };
            if policy == UpdatePolicy::NotifyOnly
                || !offer.check.added_capabilities.is_empty()
                || !card
                    .signer
                    .as_ref()
                    .is_some_and(|s| s.decision == KeyDecision::Trusted)
            {
                continue;
            }
            // This check published exactly one catalog. Any later management
            // operation wins, even if a setting is changed back to its old value.
            let revision = current.revision + 1;
            if self
                .automatic_update(card.key.clone(), &offer, policy, revision)
                .is_err()
                && !self.interrupted(revision)
            {
                let state = self.registry_state()?;
                if plugin_updates::record_failure(
                    &state.db.lock(),
                    &offer.check,
                    policy,
                    &state.stop,
                    now_ms(),
                )? {
                    journal.record(super::super::Event::PluginFailed);
                }
            }
        }
        Ok(())
    }

    fn registry_state(&self) -> Result<Arc<State>> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主已停止");
        Ok(state.clone())
    }

    fn interrupted(&self, revision: u64) -> bool {
        self.checking.is_locked()
            || self
                .registry_state()
                .ok()
                .is_none_or(|state| state.library.lock().revision != revision)
    }

    pub(super) fn check_cancellation<'a>(
        &'a self,
        state: &Arc<State>,
        baseline: Option<u64>,
    ) -> impl Fn() -> bool + use<'a> {
        let weak = Arc::downgrade(state);
        move || {
            baseline.is_some_and(|revision| {
                self.checking.is_locked()
                    || weak
                        .upgrade()
                        .is_none_or(|state| state.library.lock().revision != revision)
            })
        }
    }

    fn automatic_update(
        &self,
        key: PluginKey,
        offer: &Offer,
        policy: UpdatePolicy,
        revision: u64,
    ) -> Result<()> {
        let state = self.registry_state()?;
        let version = &offer.entry.version;
        ensure!(
            automatic_check_is_current(&state.db.lock(), &offer.check, policy, &state.stop)?
                && state
                    .revocations()?
                    .revokes(key.id.as_str(), version)
                    .is_none(),
            "候选版本已失效"
        );
        // The stop signal and weak reference do not retain the profile lease during HTTP.
        let cancelled = self.check_cancellation(&state, Some(revision));
        drop(state);
        let archive = Archive::fetch(self, &offer.source, &offer.entry, &cancelled)?;
        let prepared = {
            let state = self.registry_state()?;
            let db = SynraDb::open_read_only(&state.directory.join(DB_FILE_NAME))?;
            let package = archive.review(&db, &state.compiler()?, &offer.source, &offer.entry)?;
            package
                .into_automatic(&db, &state.directory.join("plugins"), policy)
                .map_err(packages::refusal)?
        };
        ensure!(!self.interrupted(revision), "后台升级已过期");
        let candidate = Replacement {
            key,
            check: offer.check.clone(),
            policy,
            revision,
            prepared,
        };
        let (reply, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Automatic(Box::new(candidate), reply))?;
        wait.recv_blocking().context("插件服务已停止")?
    }
}
