//! Desktop sessions can outlive a window. Only the owner of the profile lock
//! may begin or finish one. Mobile OS process eviction has different semantics.
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use synra_observe::crash::{MAX_REPORTS, RECENT_WINDOW, SAFE_MODE_THRESHOLD, now_ms};

use super::Event;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Recovery {
    #[default]
    Clean,
    Interrupted {
        count: usize,
    },
    SafeMode,
    ResumeOnRestart,
    Unavailable,
}

impl Recovery {
    pub fn plugins_paused(self) -> bool {
        matches!(
            self,
            Self::SafeMode | Self::ResumeOnRestart | Self::Unavailable
        )
    }

    pub(super) fn event(self) -> Option<Event> {
        match self {
            Self::Clean => None,
            Self::Interrupted { .. } => Some(Event::Interrupted),
            Self::SafeMode | Self::ResumeOnRestart => Some(Event::SafeMode),
            Self::Unavailable => Some(Event::RecoveryUnavailable),
        }
    }
}

const MARKER: &str = "native-session.json";
const MAX_BYTES: u64 = 1024;

// Store only launch times. A missing clean exit does not imply a panic, a
// known crash site, or even that the guest runtime had a chance to start.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    active: Option<i64>,
    interrupted: Vec<i64>,
    safe: bool,
}

impl Record {
    fn read(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(Self {
                    version: 1,
                    active: None,
                    interrupted: Vec::new(),
                    safe: false,
                });
            }
            Err(e) => return Err(e.into()),
            Ok(meta) => ensure!(
                meta.is_file() && meta.len() <= MAX_BYTES,
                "退出记录格式不正确"
            ),
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_BYTES, "退出记录过大");
        let data: Self = serde_json::from_slice(&bytes)?;
        ensure!(
            data.version == 1 && data.interrupted.len() <= MAX_REPORTS,
            "无法识别退出记录"
        );
        Ok(data)
    }

    fn save(&self, directory: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.as_file().sync_all()?;
        file.persist(directory.join(MARKER))?;
        Ok(())
    }

    fn start(&mut self, now: i64) -> Recovery {
        if let Some(previous) = self.active.replace(now) {
            if self.interrupted.len() == MAX_REPORTS {
                self.interrupted.remove(0);
            }
            self.interrupted.push(previous);
            let window = i64::try_from(RECENT_WINDOW.as_millis()).unwrap_or(i64::MAX);
            let recent = now.saturating_sub(window)..=now;
            self.safe |= self
                .interrupted
                .iter()
                .filter(|ts| recent.contains(ts))
                .count()
                >= SAFE_MODE_THRESHOLD;
        }
        if self.safe {
            Recovery::SafeMode
        } else if self.interrupted.is_empty() {
            Recovery::Clean
        } else {
            Recovery::Interrupted {
                count: self.interrupted.len(),
            }
        }
    }
}

pub(super) struct Session {
    directory: PathBuf,
    record: Option<Record>,
    status: Recovery,
}

impl Session {
    pub(super) fn begin(directory: &Path) -> Self {
        let mut status = Recovery::Unavailable;
        let record = Record::read(&directory.join(MARKER)).and_then(|mut record| {
            let next = record.start(now_ms());
            record.save(directory)?;
            status = next;
            Ok(record)
        });
        Self {
            directory: directory.to_owned(),
            record: record.ok(),
            status,
        }
    }

    pub(super) fn status(&self) -> Recovery {
        self.status
    }

    pub(super) fn acknowledge(&mut self) -> Result<Recovery> {
        let next = match self.status {
            Recovery::Interrupted { .. } => Recovery::Clean,
            Recovery::SafeMode => Recovery::ResumeOnRestart,
            _ => anyhow::bail!("没有待确认的退出记录"),
        };
        // Keep the current session active. Publish the acknowledgement only
        // after replacement succeeds, even when it races with shutdown.
        if let Some(record) = &mut self.record {
            let mut updated = record.clone();
            updated.interrupted.clear();
            updated.safe = false;
            updated.save(&self.directory)?;
            *record = updated;
            self.status = next;
        }
        Ok(self.status)
    }

    pub(super) fn finish(&self) -> Result<()> {
        if let Some(record) = &self.record {
            let mut updated = record.clone();
            updated.active = None;
            updated.save(&self.directory)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
