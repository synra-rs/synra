use std::sync::Arc;

use anyhow::{Result, ensure};
use synra_core::{install::PreparedUpdate, plugin, plugin_updates, reading_millis};
use synra_store::{PluginUpdateCheck, sqlite::now_ms};

use super::super::Manager;
use super::{PluginKey, State, UpdatePolicy, packages};

#[derive(Debug, PartialEq, Eq)]
pub(in crate::live::plugins) enum Installation {
    Inactive,
    Running,
    ActivationFailed(String),
}

impl Installation {
    // A committed upgrade must never be retried as a failed download.
    pub(in crate::live::plugins) fn report(self, journal: &crate::live::Journal) -> Result<()> {
        use crate::live::Event;
        match self {
            Self::Inactive => journal.record(Event::PluginInstalled),
            Self::Running => journal.record(Event::PluginReactivated),
            Self::ActivationFailed(message) => {
                journal.record(Event::PluginActivationFailed);
                anyhow::bail!("已安装新版本，激活失败：{message}");
            }
        }
        Ok(())
    }
}

pub(in crate::live) struct Replacement {
    pub(super) key: PluginKey,
    pub(super) check: PluginUpdateCheck,
    pub(super) policy: UpdatePolicy,
    pub(super) revision: u64,
    pub(super) prepared: PreparedUpdate,
}

impl Replacement {
    fn validate(&self, manager: &Manager, state: &State) -> Result<()> {
        manager.current(self.key.clone())?;
        let id = self.key.id.as_str();
        ensure!(
            !state.plugins_paused
                && manager.pending.is_none()
                && state.library.lock().revision == self.revision
                && self.prepared.plugin_id() == id
                && Some(self.prepared.version()) == self.check.available_version.as_deref()
                && plugin_updates::automatic_check_is_current(
                    &manager.db,
                    &self.check,
                    self.policy,
                    &state.stop
                )?
                && state
                    .revocations()?
                    .revokes(id, self.prepared.version())
                    .is_none(),
            "自动升级条件已变化"
        );
        Ok(())
    }
}

impl Manager {
    pub(in crate::live::plugins) fn replace_automatically(
        &mut self,
        state: &Arc<State>,
        update: Replacement,
    ) -> Result<Installation> {
        update.validate(self, state)?;
        let policy = update.policy;
        let check = update.check.clone();
        let result = self.switch_version(state, update);
        // The worker publishes a new revision after this command. Record
        // failures here while the attempt is still current, including migration
        // and DB write errors that never reach the network failure path.
        if result.is_err()
            && plugin_updates::record_failure(&self.db, &check, policy, &state.stop, now_ms())?
        {
            state.journal.record(crate::live::Event::PluginFailed);
        }
        result
    }

    fn switch_version(&mut self, state: &Arc<State>, update: Replacement) -> Result<Installation> {
        let id = update.key.id.clone();
        let active = if let Some(runtime) = self.runtime.clone() {
            let mut set = runtime.lock();
            if let Some(old) = set.version(&id).map(str::to_owned) {
                let stamp = reading_millis(now_ms());
                plugin::migrate(&mut set, &id, &old, update.prepared.version(), stamp)
                    .map_err(anyhow::Error::msg)?;
                self.invalidate_page(&id);
                state.stop_pointer_if(|request| request.plugin_id == id);
                plugin::deactivate(&mut set, &id, stamp);
                true
            } else {
                false
            }
        } else {
            false
        };

        // Always restore a previously running instance from the actual DB
        // record, including when cancellation or a write failure kept the old one.
        let result = update.validate(self, state).and_then(|()| {
            update
                .prepared
                .install(&mut self.db, &update.check, now_ms())
                .map_err(packages::refusal)
        });
        if result.is_ok() {
            self.failures.remove(&id);
        }
        let restored = (|| -> Result<Installation> {
            if !active
                || state.stop.is_cancelled()
                || !self
                    .db
                    .plugin_authority(id.as_str())?
                    .is_some_and(|a| a.enabled && a.trusted)
            {
                return Ok(Installation::Inactive);
            }
            self.activate(state, &id)?;
            Ok(Installation::Running)
        })()
        .unwrap_or_else(|error| {
            let message = error.to_string();
            self.failures.insert(id, message.clone());
            Installation::ActivationFailed(message)
        });
        result.map(|_| restored)
    }
}

#[cfg(test)]
mod tests {
    use super::Installation;
    use crate::live::{Event, Journal};

    #[test]
    fn an_installed_update_reports_the_actual_runtime_outcome() {
        let journal = Journal::new();
        Installation::Inactive.report(&journal).unwrap();
        Installation::Running.report(&journal).unwrap();
        assert!(
            Installation::ActivationFailed("fixture".into())
                .report(&journal)
                .is_err()
        );
        let events: Vec<_> = journal.after(0).iter().map(|e| e.event).collect();
        assert_eq!(
            events,
            [
                Event::PluginInstalled,
                Event::PluginReactivated,
                Event::PluginActivationFailed
            ]
        );
    }
}
