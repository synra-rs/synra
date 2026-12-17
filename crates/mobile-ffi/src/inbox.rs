//! Only plugin bundles appear here. A receipt cannot grant authority to run code.
use crate::{MobileError, MobileHost};
use synra_host::{PluginAction, Transfer, TransferAction, TransferState};

#[derive(uniffi::Record)]
pub struct IncomingPackage {
    pub token: String,
    pub peer_id: String,
    pub peer_name: String,
    pub label: String,
    pub received: u64,
    pub total: u64,
    pub status: PackageStatus,
}

#[derive(uniffi::Enum, PartialEq, Eq, Debug)]
pub enum PackageStatus {
    Pending,
    Receiving,
    Cancelling,
    Received,
    Declined,
    Expired,
    Cancelled,
    Failed,
}

#[derive(uniffi::Enum)]
pub enum PackageAction {
    Accept,
    Decline,
    Cancel,
    Review,
}

impl From<&Transfer> for IncomingPackage {
    fn from(row: &Transfer) -> Self {
        Self {
            token: row.id.to_string(),
            peer_id: row.peer.to_string(),
            peer_name: row.peer_name.to_string(),
            label: row.file_name.to_string(),
            received: row.received,
            total: row.total,
            status: match row.status {
                TransferState::Pending => PackageStatus::Pending,
                TransferState::Receiving => PackageStatus::Receiving,
                TransferState::Cancelling => PackageStatus::Cancelling,
                TransferState::Received => PackageStatus::Received,
                TransferState::Declined => PackageStatus::Declined,
                TransferState::Expired => PackageStatus::Expired,
                TransferState::Cancelled => PackageStatus::Cancelled,
                TransferState::Failed => PackageStatus::Failed,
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
        action: PackageAction,
    ) -> Result<(), MobileError> {
        let state = self.host.snapshot();
        if state.epoch.to_string() != epoch {
            return Err(MobileError::Stale);
        }
        let id = token.parse().map_err(|_| MobileError::InvalidId)?;
        if !state.transfers.iter().any(|t| t.is_plugin() && t.id == id) {
            return Err(MobileError::Stale);
        }
        let decision = match action {
            PackageAction::Accept => TransferAction::Accept(id),
            PackageAction::Decline => TransferAction::Decline(id),
            PackageAction::Cancel => TransferAction::Cancel(id),
            PackageAction::Review => {
                return self
                    .host
                    .manage_plugin(PluginAction::ReviewReceived(id))
                    .map_err(|_| MobileError::Package);
            }
        };
        self.host.transfer(decision).map_err(|_| MobileError::Stale)
    }
}
