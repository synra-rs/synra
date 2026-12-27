//! Only the local settings UI can change the profile's application allowlist.
//! Neither the absolute path nor the file digest is part of the guest catalog.
use super::{Host, ReviewAction, State};
use crate::RequestId;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
use synra_store::{ConfigRow, sqlite::now_ms};

mod executable;
#[cfg(test)]
mod tests;

const KEY: &str = "native.registeredApplications";
pub const MAX_APPLICATIONS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppName {
    pub id: RequestId,
    pub name: String,
    pub file_manager: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Application {
    pub(super) id: RequestId,
    path: PathBuf,
    digest: [u8; 32],
    // Selection access never grants discovery or launch permissions.
    #[serde(default)]
    file_manager: bool,
}

impl Application {
    pub(super) fn path(&self) -> &str {
        self.path.to_str().unwrap_or_default()
    }

    pub(super) fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
    }

    pub(super) fn verified(&self) -> Option<std::fs::File> {
        let (file, digest) = executable::inspect(&self.path).ok()?;
        (digest == self.digest).then_some(file)
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    entries: Vec<Application>,
    pub(super) names: Arc<[AppName]>,
}

impl Catalog {
    pub(super) fn load(rows: &[ConfigRow]) -> Self {
        rows.iter()
            .find(|row| row.key == KEY)
            .filter(|row| row.value.len() <= 256 * 1024)
            .and_then(|row| serde_json::from_str(&row.value).ok())
            .and_then(Self::build)
            .unwrap_or_default()
    }

    fn build(entries: Vec<Application>) -> Option<Self> {
        if entries.len() > MAX_APPLICATIONS {
            return None;
        }
        let mut names = Vec::<AppName>::new();
        for app in &entries {
            if !executable::valid_path(&app.path)
                || names.iter().any(|entry| {
                    entry.id == app.id
                        || (entry.file_manager == app.file_manager
                            && entry.name.eq_ignore_ascii_case(app.name()))
                })
            {
                return None;
            }
            names.push(AppName {
                id: app.id,
                name: app.name().to_owned(),
                file_manager: app.file_manager,
            });
        }
        Some(Self {
            entries,
            names: names.into(),
        })
    }

    pub(super) fn find(&self, argument: &str) -> Option<Application> {
        let id = argument.strip_prefix("synra-app://synra-app-")?;
        self.entries
            .iter()
            .find(|app| !app.file_manager && app.id.to_string() == id)
            .cloned()
    }

    pub(super) fn labels(&self) -> impl Iterator<Item = String> + '_ {
        self.names
            .iter()
            .filter(|app| !app.file_manager)
            .map(|app| format!("synra-app:synra-app-{}\t{}", app.id, app.name))
    }

    #[cfg(windows)]
    pub(super) fn file_manager(&self, image: &str) -> Option<Application> {
        self.entries
            .iter()
            .find(|app| app.file_manager && app.path().eq_ignore_ascii_case(image))
            .cloned()
    }
}

impl State {
    fn check_app_edit(&self) -> Result<()> {
        ensure!(
            self.approval.available(ReviewAction::OpenApplication),
            "applications unavailable"
        );
        ensure!(
            self.pointer_snapshot()
                .is_none_or(|s| s.phase == crate::PointerPhase::Ended),
            "remote control active"
        );
        ensure!(!self.stop.is_cancelled(), "host stopped");
        Ok(())
    }

    // Host commands serialize changes. Do not hold a catalog read lock across storage I/O.
    fn save_applications(&self, entries: Vec<Application>) -> Result<()> {
        let next = Catalog::build(entries).context("invalid or duplicate application")?;
        let value = serde_json::to_value(&next.entries)?;
        self.db.lock().set_config(KEY, &value, now_ms())?;
        *self.approval.catalog.lock() = next;
        self.signals.refresh();
        Ok(())
    }
}

impl Host {
    /// Called by the local settings worker after a native file selection.
    pub fn register_application(&self, path: PathBuf) -> Result<()> {
        self.register_program(path, false)
    }

    #[cfg(windows)]
    pub fn register_file_manager(&self, path: PathBuf) -> Result<()> {
        self.register_program(path, true)
    }

    fn register_program(&self, path: PathBuf, file_manager: bool) -> Result<()> {
        {
            let running = self.running.lock();
            running
                .as_ref()
                .context("host stopped")?
                .state
                .check_app_edit()?;
        }
        let (_guard, digest) = executable::inspect(&path)?;
        let running = self.running.lock();
        let state = &running.as_ref().context("host stopped")?.state;
        state.check_app_edit()?;
        let mut entries = state.approval.catalog.lock().entries.clone();
        entries.push(Application {
            id: RequestId::new(),
            path,
            digest,
            file_manager,
        });
        state.save_applications(entries)
    }

    pub fn unregister_application(&self, id: RequestId) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("host stopped")?.state;
        state.check_app_edit()?;
        let mut entries = state.approval.catalog.lock().entries.clone();
        let index = entries
            .iter()
            .position(|entry| entry.id == id)
            .context("unknown application")?;
        entries.remove(index);
        state.save_applications(entries)?;
        let mut slot = state.approval.slot.lock();
        if slot
            .pending
            .as_ref()
            .and_then(|p| p.application.as_ref())
            .is_some_and(|app| app.id == id)
        {
            slot.pending = None;
            state.signals.refresh();
        }
        Ok(())
    }
}
