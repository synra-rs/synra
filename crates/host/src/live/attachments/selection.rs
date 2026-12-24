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
pub(in crate::live) struct Binding {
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
        Recipient::new(&state, key, peer)?.choose(path)?.approve()
    }
}

/// Capture the host, pairing and route before opening any native dialog.
pub(in crate::live) struct Recipient {
    state: Weak<State>,
    binding: Binding,
    name: String,
    expires: Instant,
}

impl Recipient {
    pub fn new(state: &Arc<State>, key: PluginKey, peer: DeviceId) -> Result<Self> {
        let (owner, grants) = state
            .attachment_owner(&key.id, "file:transfer:send")
            .map_err(|_| anyhow::anyhow!("插件没有发送文件的权限"))?;
        let target = synra_capability::Capability::parse(&format!("device:send:{peer}"))?;
        ensure!(
            owner == key
                && super::permits(&grants, &target)
                && super::permits(
                    &grants,
                    &synra_capability::Capability::parse("device:list")?
                ),
            "插件或目标授权已变化"
        );
        let paired = state
            .db
            .lock()
            .paired_device(&peer.to_string())?
            .filter(|row| !row.blocked)
            .context("目标设备未配对或已屏蔽")?;
        let address = state
            .kernel
            .lock()
            .recent_address(peer, now_ms())
            .context("设备已离线")?;
        let binding = Binding {
            key,
            peer,
            address,
            paired_at: paired.paired_at_ms,
        };
        Ok(Self {
            state: Arc::downgrade(state),
            binding,
            name: paired.display_name,
            expires: Instant::now() + Duration::from_secs(120),
        })
    }

    pub fn into_route(self) -> (Binding, String) {
        (self.binding, self.name)
    }

    pub fn remaining(&self) -> Duration {
        self.expires.saturating_duration_since(Instant::now())
    }

    pub fn choose(self, path: &Path) -> Result<Selection> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("文件名无效")?;
        self.select(name, || {
            ensure!(path.symlink_metadata()?.is_file(), "只允许选择普通文件");
            Ok(File::open(path)?)
        })
    }

    pub fn choose_open(self, file: File, label: &str) -> Result<Selection> {
        self.select(label, || Ok(file))
    }

    fn select(self, label: &str, open: impl FnOnce() -> Result<File>) -> Result<Selection> {
        let state = self.state.upgrade().context("宿主已停止")?;
        ensure!(
            Instant::now() < self.expires
                && self.binding.current(&state)
                && self.binding.online(&state),
            "发送条件已变化"
        );
        let name = file_name(label).context("请选择名称有效的普通文件")?;
        let file = open()?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= MAX_BLOCKS * u64::from(DEFAULT_CHUNK_SIZE),
            "文件类型或大小超出传输限制"
        );
        let pick = Pick {
            binding: self.binding,
            file,
            name,
            len: meta.len(),
            modified: meta.modified()?,
            expires: self.expires,
        };
        Ok(Selection {
            state: self.state,
            recipient: self.name,
            pick,
        })
    }
}

/// Holds the descriptor privately until confirmation, outside the guest's handle registry.
pub(in crate::live) struct Selection {
    state: Weak<State>,
    pub recipient: String,
    pick: Pick,
}

impl Selection {
    pub fn key(&self) -> &PluginKey {
        &self.pick.binding.key
    }

    pub fn remaining(&self) -> Duration {
        self.pick.expires.saturating_duration_since(Instant::now())
    }

    pub fn peer(&self) -> DeviceId {
        self.pick.binding.peer
    }
    pub fn file_name(&self) -> &str {
        &self.pick.name
    }
    pub fn size(&self) -> u64 {
        self.pick.len
    }

    pub fn approve(self) -> Result<ApprovedFile> {
        let state = self.state.upgrade().context("宿主已停止")?;
        let pick = self.pick;
        ensure!(pick.expires > Instant::now(), "文件选择已过期");
        ensure!(
            pick.binding.current(&state) && pick.binding.online(&state),
            "发送条件已变化"
        );
        let handle = RequestId::new();
        let mut ledger = state.attachments.lock();
        let now = Instant::now();
        ensure!(pick.expires > now, "文件选择已过期");
        ledger.expire_picks(now);
        ensure!(ledger.picks.len() < 16, "待处理的文件选择过多");
        ledger.picks.insert(handle, pick);
        Ok(ApprovedFile {
            state: Arc::downgrade(&state),
            handle,
        })
    }
}
