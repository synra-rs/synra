//! Physical storage for the scoped index. Only platform-created UUIDs select
//! directories. A row stays invisible until the receiver has synced and verified it.
use super::{Delivery, RequestId, State, file_name};
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use synra_core::listener::IncomingTransfer;
use synra_protocol::{PluginId, session::TransferAbortReason};
use synra_store::{
    SynraDb,
    sqlite::{
        files::{FileError, FileRecord, FileScope, PendingFile},
        now_ms,
    },
};

pub(super) const RECEIVE: &str = "file:transfer:receive";

fn directory(path: &Path, create: bool) -> io::Result<()> {
    if create
        && let Err(e) = fs::create_dir(path)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(())
}

pub(super) fn folder(
    root: &Path,
    space: RequestId,
    id: RequestId,
    create: bool,
) -> io::Result<PathBuf> {
    let base = root.join("plugin-files");
    directory(&base, create)?;
    let private = base.join(space.to_string());
    directory(&private, create)?;
    let target = private.join(id.to_string());
    if create {
        fs::create_dir(&target)?;
    }
    directory(&target, false)?;
    Ok(target)
}

pub(super) fn erase(root: &Path, ticket: PendingFile) -> io::Result<()> {
    let dir = match folder(root, ticket.space(), ticket.id(), false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let mut entries = fs::read_dir(&dir)?;
    if let Some(item) = entries.next().transpose()? {
        if entries.next().is_some()
            || !item.file_type()?.is_file()
            || !item.file_name().to_string_lossy().starts_with("file-")
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::remove_file(item.path())?;
    }
    fs::remove_dir(dir)
}

/// Called under the exclusive profile lease before starting any network workers.
/// A locked file is retried next time and continues to count against its owner's quota.
pub(in crate::live) fn recover_files(db: &SynraDb, root: &Path) -> Result<()> {
    let mut after = None;
    loop {
        let batch = db.pending_files(after)?;
        let Some(last) = batch.last().copied() else {
            return Ok(());
        };
        after = Some(last);
        for ticket in batch {
            if erase(root, ticket).is_ok() {
                db.finish_file_cleanup(ticket)?;
            } else {
                tracing::warn!("private file cleanup deferred");
            }
        }
    }
}

impl State {
    /// The exact receive grant doubles as the manifest's opt-in handler declaration.
    pub(super) fn destination(&self, id: &PluginId) -> Result<Delivery, TransferAbortReason> {
        use TransferAbortReason::{PluginDenied, PluginMissing, PluginUnavailable};
        let library = self.library.lock().clone();
        let plugin = library.find_by_id(id.as_str()).ok_or(PluginMissing)?;
        if self.plugins_paused
            || !plugin.active
            || !plugin.capabilities.iter().any(|c| c.name == RECEIVE)
        {
            return Err(PluginUnavailable);
        }
        let (owner, _) = self
            .attachment_owner(id, RECEIVE)
            .map_err(|_| PluginDenied)?;
        if owner != plugin.key {
            return Err(PluginUnavailable);
        }
        Ok(Delivery::new(owner, false))
    }

    pub(super) fn prepare_delivery(
        &self,
        task: RequestId,
        file: &IncomingTransfer,
    ) -> Result<Staged<'_>> {
        let rows = self.transfers.snapshot();
        let row = rows
            .iter()
            .find(|row| row.id == task)
            .context("接收任务已失效")?;
        let delivery = row.file.as_ref().context("缺少接收插件")?;
        let (key, _) = self
            .attachment_owner(&delivery.owner.id, RECEIVE)
            .map_err(|_| anyhow::anyhow!("接收权限已失效"))?;
        ensure!(key == delivery.owner && row.peer == file.peer());
        let record = FileRecord {
            id: delivery.file_id,
            task,
            name: row.file_name.to_string(),
            bytes: file.request().byte_length,
            source: Some(file.peer()),
            created_ms: now_ms(),
        };
        Staged::reserve(self, &key, record)
    }
}

pub(super) struct Staged<'a> {
    host: &'a State,
    scope: FileScope,
    pending: Option<PendingFile>,
    pub(super) path: PathBuf,
    pub(super) owner: super::super::plugins::PluginKey,
    size: u64,
}

impl<'a> Staged<'a> {
    pub(super) fn reserve(
        host: &'a State,
        owner: &super::super::plugins::PluginKey,
        record: FileRecord,
    ) -> Result<Self> {
        ensure!(file_name(&record.name).is_some());
        let (scope, ticket) = {
            let db = host.db.lock();
            let scope = db.file_scope(owner.id.as_str(), owner.revision)?;
            (scope, db.reserve_file(scope, &record)?)
        };
        let folder = match folder(&host.directory, ticket.space(), record.id, true) {
            Ok(dir) => dir,
            Err(e) => {
                host.db.lock().finish_file_cleanup(ticket)?;
                return Err(e.into());
            }
        };
        Ok(Self {
            host,
            scope,
            pending: Some(ticket),
            size: record.bytes,
            owner: owner.clone(),
            path: folder.join(format!("file-{}", record.name)),
        })
    }

    pub(super) fn publish(&mut self, network_task: Option<RequestId>) -> io::Result<PathBuf> {
        let ticket = self.pending.ok_or(io::ErrorKind::InvalidInput)?;
        let metadata = self.path.symlink_metadata()?;
        if !metadata.is_file() || metadata.len() != self.size {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let db = self.host.db.lock();
        let commit = || {
            db.publish_file(self.scope, ticket).map_err(|e| match e {
                FileError::Unavailable => io::Error::from(io::ErrorKind::Interrupted),
                _ => io::Error::other(e),
            })
        };
        match network_task {
            Some(id) => self.host.transfers.commit_file(id, commit)?,
            None => commit()?,
        }
        self.pending = None;
        Ok(self.path.clone())
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if let Some(ticket) = self.pending
            && erase(&self.host.directory, ticket).is_ok()
        {
            let _ = self.host.db.lock().finish_file_cleanup(ticket);
        }
    }
}
