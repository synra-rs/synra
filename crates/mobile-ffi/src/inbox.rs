//! The caller chooses a typed inbox. A receipt cannot grant authority to run code.
use crate::{MobileError, MobileHost};
use synra_host::{PluginAction, Transfer, TransferAction, TransferState};

#[derive(uniffi::Record)]
pub struct InboxCounts {
    pub pending_files: u32,
    pub receiving_files: u32,
    pub pending_packages: u32,
    pub received_packages: u32,
}

impl From<synra_host::InboxStats> for InboxCounts {
    fn from(stats: synra_host::InboxStats) -> Self {
        Self {
            pending_files: stats.pending_files,
            receiving_files: stats.receiving_files,
            pending_packages: stats.pending_packages,
            received_packages: stats.received_packages,
        }
    }
}

#[derive(uniffi::Record)]
pub struct InstallPrompt {
    pub publisher: String,
    pub fingerprint: Option<String>,
    pub grants: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct IncomingTransfer {
    pub requested_by: Option<String>,
    pub address: String,
    pub package_offer: bool,
    pub remaining_ms: u64,
    pub review: Option<InstallPrompt>,
    pub active: bool,
    pub token: String,
    pub peer_id: String,
    pub peer_name: String,
    pub label: String,
    pub received: u64,
    pub total: u64,
    pub status: TransferStatus,
}

#[derive(uniffi::Enum, PartialEq, Eq, Debug)]
pub enum TransferStatus {
    Pending,
    Reviewing,
    InvalidPackage,
    InstallFailed,
    Requesting,
    RequestFailed,
    Receiving,
    Cancelling,
    Received,
    Declined,
    Expired,
    Cancelled,
    StorageFull,
    WriteDenied,
    StorageFailed,
    Failed,
}

#[derive(uniffi::Enum)]
pub enum ReceiveAction {
    Later,
    Accept,
    Install,
    Decline,
    Cancel,
    Review,
}

impl From<&Transfer> for IncomingTransfer {
    fn from(row: &Transfer) -> Self {
        Self {
            requested_by: row.requested_by().map(ToString::to_string),
            active: row.status.active(),
            address: row.address.to_string(),
            package_offer: row.is_plugin(),
            remaining_ms: row
                .deadline
                .saturating_duration_since(std::time::Instant::now())
                .as_millis() as u64,
            review: row.review.as_ref().map(|info| InstallPrompt {
                publisher: info.publisher.clone(),
                fingerprint: info.fingerprint.clone(),
                grants: info.grants.clone(),
            }),
            token: row.id.to_string(),
            peer_id: row.peer.to_string(),
            peer_name: row.peer_name.to_string(),
            label: if row.is_plugin() {
                format!("插件包 · {}", row.file_name)
            } else {
                row.file_name.to_string()
            },
            received: row.received,
            total: row.total,
            status: match row.status {
                TransferState::Reviewing => TransferStatus::Reviewing,
                TransferState::InvalidPackage => TransferStatus::InvalidPackage,
                TransferState::InstallFailed => TransferStatus::InstallFailed,
                TransferState::Pending => TransferStatus::Pending,
                TransferState::RequestFailed(_) => TransferStatus::RequestFailed,
                TransferState::Requesting => TransferStatus::Requesting,
                TransferState::Receiving => TransferStatus::Receiving,
                TransferState::Cancelling => TransferStatus::Cancelling,
                TransferState::Received => TransferStatus::Received,
                TransferState::Declined => TransferStatus::Declined,
                TransferState::Expired => TransferStatus::Expired,
                TransferState::Cancelled => TransferStatus::Cancelled,
                TransferState::StorageFull => TransferStatus::StorageFull,
                TransferState::WriteDenied => TransferStatus::WriteDenied,
                TransferState::StorageFailed => TransferStatus::StorageFailed,
                TransferState::Failed => TransferStatus::Failed,
            },
        }
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn incoming_package(
        &self,
        epoch: String,
        token: String,
        action: ReceiveAction,
    ) -> Result<(), MobileError> {
        self.receive(epoch, token, action, true)
    }

    pub fn incoming_file(
        &self,
        epoch: String,
        token: String,
        action: ReceiveAction,
    ) -> Result<(), MobileError> {
        self.receive(epoch, token, action, false)
    }
}

impl MobileHost {
    fn receive(
        &self,
        epoch: String,
        token: String,
        action: ReceiveAction,
        package: bool,
    ) -> Result<(), MobileError> {
        let state = self.host.snapshot();
        if state.epoch.to_string() != epoch {
            return Err(MobileError::Stale);
        }
        let id = token.parse().map_err(|_| MobileError::InvalidId)?;
        let row = state
            .transfers
            .iter()
            .find(|t| t.is_plugin() == package && t.id == id)
            .ok_or(MobileError::Stale)?;
        let decision = match action {
            ReceiveAction::Later => TransferAction::Later(id),
            ReceiveAction::Accept if row.status == TransferState::Pending => row.acceptance(),
            ReceiveAction::Install if package && row.status == TransferState::Reviewing => {
                row.acceptance()
            }
            ReceiveAction::Accept | ReceiveAction::Install => return Err(MobileError::Stale),
            ReceiveAction::Decline => TransferAction::Decline(id),
            ReceiveAction::Cancel => TransferAction::Cancel(id),
            ReceiveAction::Review if !package => return Err(MobileError::Unavailable),
            ReceiveAction::Review => {
                return self
                    .host
                    .manage_plugin(PluginAction::ReviewReceived(id))
                    .map_err(|_| MobileError::Package);
            }
        };
        self.host.transfer(decision).map_err(|_| MobileError::Stale)
    }
}
