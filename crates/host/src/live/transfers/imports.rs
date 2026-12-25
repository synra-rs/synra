//! Local picker handles have no device binding and cannot be spent on a send.
use super::{Host, RequestId, State, TransferId, file_name, vault::Staged};
use crate::PluginKey;
use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::{Read, Seek, Write},
    sync::{Arc, Weak},
    time::{Duration, Instant, SystemTime},
};
use synra_plugin_host::CallError;
use synra_store::sqlite::{
    files::{FileError, FileRecord},
    now_ms,
};

const GRANT: &str = "file:private:import";
const LIMIT: usize = 2;

pub struct ImportHandle {
    host: Weak<State>,
    id: RequestId,
}
impl ImportHandle {
    pub fn id(&self) -> RequestId {
        self.id
    }
}

impl Drop for ImportHandle {
    fn drop(&mut self) {
        if let Some(host) = self.host.upgrade() {
            host.imports.lock().choices.remove(&self.id);
        }
    }
}

struct Choice {
    file: File,
    modified: SystemTime,
    size: u64,
    name: String,
    owner: PluginKey,
    expires: Instant,
}

#[derive(Default)]
pub(in crate::live) struct Imports {
    choices: HashMap<RequestId, Choice>,
    jobs: VecDeque<Arc<Import>>,
}

pub(in crate::live) struct Import {
    owner: PluginKey,
    record: FileRecord,
    progress: Mutex<Progress>,
}

struct Progress {
    bytes: u64,
    phase: &'static str,
}

impl Imports {
    pub(in crate::live) fn tasks(&self, owner: &PluginKey) -> Vec<Value> {
        self.jobs
            .iter()
            .filter(|job| &job.owner == owner)
            .map(|job| job.task())
            .collect()
    }
    pub(in crate::live) fn find(&self, owner: &PluginKey, id: TransferId) -> Option<Arc<Import>> {
        self.jobs
            .iter()
            .find(|job| &job.owner == owner && job.record.task.as_uuid() == id.as_uuid())
            .cloned()
    }
}

impl Host {
    /// Register a user-selected descriptor for an import in this installation only.
    pub fn approve_import(
        &self,
        key: PluginKey,
        mut file: File,
        name: &str,
    ) -> Result<ImportHandle> {
        let host = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        let (owner, _) = host
            .attachment_owner(&key.id, GRANT)
            .map_err(|_| anyhow::anyhow!("没有导入权限"))?;
        ensure!(owner == key, "插件授权已变化");
        let name = file_name(name).context("文件名不可用")?.to_string();
        let info = file.metadata()?;
        ensure!(info.is_file(), "只能导入普通文件");
        file.rewind()?;
        let id = RequestId::new();
        let now = Instant::now();
        let mut imports = host.imports.lock();
        imports.choices.retain(|_, pick| pick.expires > now);
        ensure!(imports.choices.len() < 16, "选择数量已达上限");
        imports.choices.insert(
            id,
            Choice {
                file,
                modified: info.modified()?,
                size: info.len(),
                name,
                owner,
                expires: now + Duration::from_secs(120),
            },
        );
        Ok(ImportHandle {
            host: Arc::downgrade(&host),
            id,
        })
    }
}

fn denied() -> CallError {
    CallError::new(CallError::CAPABILITY_DENIED, "文件选择已失效")
}
fn busy() -> CallError {
    CallError::new(CallError::QUOTA_EXCEEDED, "导入任务已达上限")
}

impl State {
    pub(super) fn import_file(
        self: &Arc<Self>,
        owner: &PluginKey,
        id: RequestId,
    ) -> Result<String, CallError> {
        let mut ledger = self.imports.lock();
        if !ledger
            .choices
            .get(&id)
            .is_some_and(|c| c.owner == *owner && c.expires > Instant::now())
        {
            return Err(denied());
        }
        if ledger.jobs.iter().filter(|job| job.active()).count() >= LIMIT {
            return Err(busy());
        }
        let choice = ledger.choices.remove(&id).ok_or_else(denied)?;
        let task = RequestId::new();
        let job = Arc::new(Import {
            owner: owner.clone(),
            record: FileRecord {
                id: RequestId::new(),
                task,
                name: choice.name.clone(),
                bytes: choice.size,
                source: None,
                created_ms: now_ms(),
            },
            progress: Mutex::new(Progress {
                bytes: 0,
                phase: "transferring",
            }),
        });
        if ledger.jobs.len() >= 32
            && let Some(i) = ledger.jobs.iter().rposition(|job| !job.active())
        {
            ledger.jobs.remove(i);
        }
        ledger.jobs.push_front(job.clone());
        drop(ledger);
        let host = self.clone();
        if self.stop.is_cancelled()
            || self
                .outbound_workers
                .lock()
                .spawn_limited("file-import", LIMIT, move || {
                    if let Err(e) = job.copy(&host, choice) {
                        let mut progress = job.progress.lock();
                        progress.phase = if progress.phase == "cancelling" {
                            "cancelled"
                        } else if matches!(e.downcast_ref::<FileError>(), Some(FileError::Quota)) {
                            "file_quota"
                        } else {
                            "storageFailed"
                        };
                    }
                    host.views.transfer(&job.owner);
                })
                .is_err()
        {
            self.imports
                .lock()
                .jobs
                .retain(|job| job.record.task != task);
            return Err(busy());
        }
        Ok(task.to_string())
    }
}

impl Import {
    fn active(&self) -> bool {
        matches!(self.progress.lock().phase, "transferring" | "cancelling")
    }

    pub(in crate::live) fn task(&self) -> Value {
        let progress = self.progress.lock();
        let file = &self.record;
        json!({"id":file.task,"startedMs":file.created_ms,"direction":"import","name":file.name,
            "state":progress.phase,"received":progress.bytes,"total":file.bytes,
            "cancellable":progress.phase=="transferring","fileId":(progress.phase=="completed").then_some(file.id)})
    }

    pub(in crate::live) fn cancel(&self) -> Result<(), CallError> {
        let mut progress = self.progress.lock();
        if progress.phase != "transferring" {
            return Err(denied());
        }
        progress.phase = "cancelling";
        Ok(())
    }

    fn copy(&self, host: &State, mut choice: Choice) -> Result<()> {
        let mut staged = Staged::reserve(host, &self.owner, self.record.clone())?;
        let mut out = File::create_new(&staged.path)?;
        let mut buffer = vec![0; 128 * 1024];
        let mut left = choice.size;
        let mut next = Instant::now();
        while left > 0 {
            ensure!(!host.stop.is_cancelled() && self.progress.lock().phase == "transferring");
            let count = choice.file.read(&mut buffer)?;
            ensure!(count > 0 && count as u64 <= left);
            out.write_all(&buffer[..count])?;
            left -= count as u64;
            if Instant::now() >= next {
                ensure!(
                    host.attachment_owner(&self.owner.id, GRANT)
                        .is_ok_and(|(k, _)| k == self.owner)
                );
                self.progress.lock().bytes = choice.size - left;
                host.views.transfer(&self.owner);
                next = Instant::now() + Duration::from_millis(100);
            }
        }
        out.sync_all()?;
        drop(out);
        let meta = choice.file.metadata()?;
        ensure!(meta.modified()? == choice.modified && meta.len() == choice.size);
        let mut progress = self.progress.lock();
        ensure!(progress.phase == "transferring" && !host.stop.is_cancelled());
        staged.publish(None)?;
        progress.phase = "completed";
        progress.bytes = choice.size;
        Ok(())
    }
}
