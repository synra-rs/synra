//! A local request ID binds one user decision to one incoming transfer.
//! No remote name or transfer ID is usable as a path or an approval token.
mod desk;
mod imports;
pub use imports::ImportHandle;
pub(super) use imports::Imports;
mod private;
mod pull;
mod receive;
mod tasks;
mod vault;
pub(super) use vault::recover_files;
#[cfg(test)]
mod tests;

use std::{net::IpAddr, path::Path, sync::Arc, time::Instant};

use anyhow::{Context, Result, ensure};
use synra_protocol::{PluginId, TransferId};

use super::{Host, State};
use crate::{DeviceId, RequestId};
pub(super) use desk::Desk;
pub(super) use receive::name as file_name;

pub(super) const MAX_INCOMING: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferState {
    Requesting,
    RequestFailed(synra_core::listener::FileIssue),
    Pending,
    Reviewing,
    Receiving,
    Cancelling,
    Received,
    Declined,
    Expired,
    Cancelled,
    StorageFull,
    WriteDenied,
    StorageFailed,
    InvalidPackage,
    InstallFailed,
    Failed,
}

impl TransferState {
    pub fn awaiting(self) -> bool {
        matches!(self, Self::Pending | Self::Reviewing)
    }

    pub fn active(self) -> bool {
        self.awaiting() || matches!(self, Self::Requesting | Self::Receiving | Self::Cancelling)
    }
}

#[derive(Clone, Debug)]
pub(super) struct IncomingBundle {
    pub peer: DeviceId,
    pub paired_at: i64,
    // A review or a retained snapshot may outlive the bounded transfer history.
    staging: Option<Arc<tempfile::TempDir>>,
    pub id: PluginId,
    pub version: String,
    pub digest: String,
}

#[derive(Clone, Debug)]
pub struct InstallReview {
    pub publisher: String,
    pub fingerprint: Option<String>,
    pub grants: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Transfer {
    pub deferred: bool,
    pub review: Option<Arc<InstallReview>>,
    pub finished: Option<Instant>,
    pub id: RequestId,
    pub peer: DeviceId,
    pub peer_name: Arc<str>,
    pub address: IpAddr,
    pub file_name: Arc<str>,
    pub total: u64,
    pub received: u64,
    pub status: TransferState,
    pub started_at: time::OffsetDateTime,
    pub saved_path: Option<Arc<Path>>,
    pub deadline: Instant,
    pub(super) bundle: Option<IncomingBundle>,
    file: Option<Delivery>,
    remote: TransferId,
}

#[derive(Clone, Debug)]
struct Delivery {
    owner: super::plugins::PluginKey,
    file_id: RequestId,
    requested: bool,
}

impl Delivery {
    fn new(owner: super::plugins::PluginKey, requested: bool) -> Self {
        Self {
            owner,
            requested,
            file_id: RequestId::new(),
        }
    }
}

impl Transfer {
    /// Destination verified against the local installation, independent of the display name.
    pub fn recipient(&self) -> Option<&PluginId> {
        self.file.as_ref().map(|f| &f.owner.id)
    }

    /// The initiating panel already shows this request's progress and outcome.
    pub fn requested_by(&self) -> Option<&PluginId> {
        self.file
            .as_ref()
            .filter(|f| f.requested)
            .map(|f| &f.owner.id)
    }

    pub fn is_plugin(&self) -> bool {
        self.bundle.is_some()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TransferAction {
    Later(RequestId),
    Inspect(RequestId),
    Accept(RequestId),
    /// Approve this paired plugin offer, including installation and local grants.
    AcceptAndInstall(RequestId),
    Decline(RequestId),
    Cancel(RequestId),
}

impl Host {
    /// A command acknowledges a state transition, not completion of the file.
    pub fn transfer(&self, action: TransferAction) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        if let TransferAction::Accept(id)
        | TransferAction::Inspect(id)
        | TransferAction::AcceptAndInstall(id) = action
        {
            let peer = state.transfers.peer(id).context("接收请求已失效")?;
            ensure!(state.paired_name(peer)?.is_some(), "设备关系已变化");
        }
        state.transfers.decide(action)
    }
}

impl State {
    fn paired_name(&self, peer: DeviceId) -> Result<Option<String>> {
        Ok(self
            .db
            .lock()
            .paired_device(&peer.to_string())?
            .filter(|row| !row.blocked)
            .map(|row| row.display_name))
    }
}
