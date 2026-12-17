//! An opaque handle can only spend a choice made by the trusted foreground host.
use std::{
    fs::File,
    net::SocketAddr,
    path::Path,
    sync::{Arc, Weak},
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, Result, ensure};
use synra_core::transfer::{DEFAULT_CHUNK_SIZE, MAX_BLOCKS};
use synra_protocol::DeviceId;
use synra_store::sqlite::now_ms;

use super::{Host, PluginKey, RequestId, State};
use crate::live::transfers::file_name;

/// The requesting foreground session holds this until the guest consumes the ID.
/// Closing the session drops an unused selection and its open descriptor.
pub struct ApprovedFile {
    state: Weak<State>,
    handle: RequestId,
}

impl ApprovedFile {
    pub fn handle(&self) -> RequestId {
        self.handle
    }
}

impl Drop for ApprovedFile {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            state.attachments.lock().picks.remove(&self.handle);
        }
    }
}

#[derive(Clone)]
pub(super) struct Binding {
    pub key: PluginKey,
    pub peer: DeviceId,
    pub address: SocketAddr,
    paired_at: i64,
}

impl Binding {
    pub fn current(&self, state: &State) -> bool {
        if state.stop.is_cancelled() {
            return false;
        }
        let db = state.db.lock();
        db.plugin_authority(self.key.id.as_str())
            .ok()
            .flatten()
            .is_some_and(|a| a.enabled && a.trusted && a.revision == self.key.revision)
            && db
                .paired_device(&self.peer.to_string())
                .ok()
                .flatten()
                .is_some_and(|row| !row.blocked && row.paired_at_ms == self.paired_at)
    }

    pub fn online(&self, state: &State) -> bool {
        state.kernel.lock().recent_address(self.peer, now_ms()) == Some(self.address)
    }
}

pub(super) struct Pick {
    pub binding: Binding,
    pub file: File,
    pub name: Arc<str>,
    pub len: u64,
    pub modified: SystemTime,
    pub expires: Instant,
}

impl Host {
    /// Use off the UI thread after the user picks a file and approves the named recipient.
    /// Only the opaque ID may cross the plugin boundary. Never pass a guest-provided path.
    pub fn approve_attachment(
        &self,
        key: PluginKey,
        peer: DeviceId,
        path: &Path,
    ) -> Result<ApprovedFile> {
        let state = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(file_name)
            .context("请选择名称有效的普通文件")?;
        let (owner, grants) = state
            .attachment_owner(&key.id, "file:transfer:send")
            .map_err(|_| anyhow::anyhow!("插件没有发送文件的权限"))?;
        let target = synra_capability::Capability::parse(&format!("device:send:{peer}"))?;
        ensure!(
            owner == key && super::permits(&grants, &target),
            "插件或目标授权已变化"
        );
        let paired_at = state
            .db
            .lock()
            .paired_device(&peer.to_string())?
            .filter(|row| !row.blocked)
            .context("目标设备未配对或已屏蔽")?
            .paired_at_ms;
        let address = state
            .kernel
            .lock()
            .recent_address(peer, now_ms())
            .context("设备已离线")?;
        let binding = Binding {
            key,
            peer,
            address,
            paired_at,
        };
        ensure!(path.symlink_metadata()?.is_file(), "只允许选择普通文件");
        let file = File::open(path)?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= MAX_BLOCKS * u64::from(DEFAULT_CHUNK_SIZE),
            "文件类型或大小超出传输限制"
        );
        let pick = Pick {
            binding,
            file,
            name,
            len: meta.len(),
            modified: meta.modified()?,
            expires: Instant::now() + Duration::from_secs(120),
        };
        ensure!(
            pick.binding.current(&state) && pick.binding.online(&state),
            "发送条件已变化"
        );
        let handle = RequestId::new();
        let mut ledger = state.attachments.lock();
        ledger.picks.retain(|_, pick| pick.expires > Instant::now());
        ensure!(ledger.picks.len() < 16, "待处理的文件选择过多");
        ledger.picks.insert(handle, pick);
        Ok(ApprovedFile {
            state: Arc::downgrade(&state),
            handle,
        })
    }
}
