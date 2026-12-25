//! One host-owned outbox per profile. Guest calls never wait for file or network I/O.
mod selection;
mod worker;

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use parking_lot::Mutex;
use synra_capability::Capability;
use synra_core::transfer::{
    AcknowledgedProgress, DEFAULT_CHUNK_SIZE, TransferLifecycle, TransferOutcome, TransferState,
};
use synra_plugin_host::CallError;
use synra_protocol::{PluginId, RequestId, TransferId};

use super::{
    Host, State,
    plugins::{PluginKey, permits},
};
pub use selection::ApprovedFile;
pub(super) use selection::Binding;
use selection::Pick;
pub(super) use selection::{Recipient, Selection};

const ACTIVE: usize = 4;
const HISTORY: usize = 64;
type Reply<T> = Result<T, CallError>;

#[derive(Default)]
pub(super) struct Ledger {
    picks: HashMap<RequestId, Pick>,
    jobs: VecDeque<Arc<Job>>,
}

impl Ledger {
    pub(super) fn expire_picks(&mut self, now: Instant) -> usize {
        let before = self.picks.len();
        self.picks.retain(|_, pick| pick.expires > now);
        before - self.picks.len()
    }
}

struct Job {
    id: TransferId,
    binding: Binding,
    name: Arc<str>,
    started_ms: i64,
    cancel: AtomicBool,
    progress: Mutex<TransferLifecycle>,
}

fn denied() -> CallError {
    CallError::new(CallError::CAPABILITY_DENIED, "文件选择或传输不可用")
}

fn busy() -> CallError {
    CallError::new(CallError::QUOTA_EXCEEDED, "发送任务已达上限")
}

impl Job {
    fn done(&self) -> bool {
        matches!(self.progress.lock().state(), TransferState::Finished { .. })
    }

    fn task(&self) -> serde_json::Value {
        let life = self.progress.lock();
        let phase = match life.state() {
            TransferState::Finished { outcome, .. } => match outcome {
                TransferOutcome::Completed => "completed",
                TransferOutcome::Unconfirmed => "unconfirmed",
                TransferOutcome::Cancelled => "cancelled",
                TransferOutcome::Failed(synra_core::transfer::TransferFailure::PeerAborted(
                    reason,
                )) => reason.as_str(),
                TransferOutcome::Failed(_) => "failed",
            },
            _ if self.cancel.load(Ordering::Acquire) => "cancelling",
            TransferState::Queued => "queued",
            TransferState::Transferring => "transferring",
        };
        let received = life.progress().bytes;
        let total = life.total().bytes;
        drop(life);
        serde_json::json!({
            "id":self.id, "state":phase,"acknowledged":received,"total":total,
            "direction":"send", "peer":self.binding.peer, "name":&*self.name,
            "startedMs":self.started_ms, "cancellable":matches!(phase,"queued"|"transferring")
        })
    }
}

impl State {
    pub(super) fn attachment_owner(
        &self,
        id: &PluginId,
        capability: &str,
    ) -> Reply<(PluginKey, Vec<synra_store::PluginGrantRow>)> {
        let auth = self
            .db
            .lock()
            .plugin_ui_snapshot(id.as_str())
            .map_err(|_| denied())?
            .filter(|auth| auth.authority.enabled && auth.authority.trusted)
            .ok_or_else(denied)?;
        if !permits(
            &auth.grants,
            &Capability::parse(capability).map_err(|_| denied())?,
        ) {
            return Err(denied());
        }
        Ok((
            PluginKey {
                id: id.clone(),
                revision: auth.authority.revision,
            },
            auth.grants,
        ))
    }

    fn owned_job(&self, owner: &PluginKey, id: TransferId) -> Reply<Arc<Job>> {
        self.attachments
            .lock()
            .jobs
            .iter()
            .find(|job| job.id == id && &job.binding.key == owner)
            .cloned()
            .ok_or_else(denied)
    }

    pub(super) fn attachment_tasks(&self, plugin: &PluginId) -> Reply<String> {
        let (owner, _) = self.attachment_owner(plugin, "file:transfer:read")?;
        let mut jobs = self.incoming_tasks(&owner);
        jobs.extend(self.imports.lock().tasks(&owner));
        jobs.extend(
            self.attachments
                .lock()
                .jobs
                .iter()
                .filter(|job| job.binding.key == owner)
                .map(|job| job.task()),
        );
        jobs.sort_by_key(|job| std::cmp::Reverse(job["startedMs"].as_i64().unwrap_or_default()));
        Ok(serde_json::Value::Array(jobs).to_string())
    }

    pub(super) fn attachment_status(&self, plugin: &PluginId, id: TransferId) -> Reply<String> {
        let (owner, _) = self.attachment_owner(plugin, "file:transfer:read")?;
        if let Some(row) = self.incoming_task(&owner, id) {
            return Ok(row.task().to_string());
        }
        if let Some(job) = self.imports.lock().find(&owner, id) {
            return Ok(job.task().to_string());
        }
        Ok(self.owned_job(&owner, id)?.task().to_string())
    }

    pub(super) fn cancel_attachment(&self, plugin: &PluginId, id: TransferId) -> Reply<()> {
        let (owner, _) = self.attachment_owner(plugin, "file:transfer:cancel")?;
        if let Some(row) = self.incoming_task(&owner, id) {
            let action = if row.status == crate::TransferState::Pending {
                crate::TransferAction::Decline(row.id)
            } else {
                crate::TransferAction::Cancel(row.id)
            };
            return self.transfers.decide(action).map_err(|_| denied());
        }
        if let Some(job) = self.imports.lock().find(&owner, id) {
            job.cancel()?;
            self.views.transfer(&owner);
            return Ok(());
        }
        let job = self.owned_job(&owner, id)?;
        if job.done() {
            return Err(denied());
        }
        job.cancel.store(true, Ordering::Release);
        self.views.transfer(&job.binding.key);
        Ok(())
    }

    pub(super) fn send_attachment(
        self: &Arc<Self>,
        plugin: &PluginId,
        handle: RequestId,
        limit: u32,
    ) -> Reply<TransferId> {
        self.send_file_reply(plugin, handle, limit, None)
    }

    pub(super) fn send_file_reply(
        self: &Arc<Self>,
        plugin: &PluginId,
        handle: RequestId,
        limit: u32,
        reply: Option<synra_core::PeerLink>,
    ) -> Reply<TransferId> {
        let (owner, _) = self.attachment_owner(plugin, "file:transfer:send")?;
        let binding = self
            .attachments
            .lock()
            .picks
            .get(&handle)
            .filter(|pick| pick.binding.key == owner && pick.expires > Instant::now())
            .map(|pick| pick.binding.clone())
            .ok_or_else(denied)?;
        if !binding.current(self) || !binding.online(self) {
            self.attachments.lock().picks.remove(&handle);
            return Err(denied());
        }
        let mut ledger = self.attachments.lock();
        ledger.expire_picks(Instant::now());
        let open = ledger.jobs.iter().filter(|job| !job.done());
        if open.clone().count() >= ACTIVE
            || open.filter(|job| job.binding.key == owner).count() >= limit as usize
        {
            return Err(busy());
        }
        let pick = ledger.picks.remove(&handle).ok_or_else(denied)?;
        // Check again on the worker before reading. Never carry a registry lock over I/O.
        let total = AcknowledgedProgress {
            bytes: pick.len,
            blocks: pick.len.div_ceil(u64::from(DEFAULT_CHUNK_SIZE)).max(1) as u32,
        };
        let job = Arc::new(Job {
            id: TransferId::new(),
            binding: pick.binding,
            name: pick.name.clone(),
            started_ms: synra_store::sqlite::now_ms(),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(TransferLifecycle::new(total)),
        });
        let id = job.id;
        if ledger.jobs.len() >= HISTORY + ACTIVE
            && let Some(old) = ledger.jobs.iter().rposition(|previous| previous.done())
        {
            ledger.jobs.remove(old);
        }
        ledger.jobs.push_front(job.clone());
        drop(ledger);
        let state = self.clone();
        let mut workers = self.outbound_workers.lock();
        if self.stop.is_cancelled()
            || workers
                .spawn_limited("attachment", ACTIVE, move || {
                    job.run(&state, pick.file, &pick.name, pick.modified, reply);
                })
                .is_err()
        {
            self.attachments.lock().jobs.retain(|job| job.id != id);
            return Err(busy());
        }
        Ok(id)
    }
}
