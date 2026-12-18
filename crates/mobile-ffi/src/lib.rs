//! Mobile adapters for the shared native Host. No platform UI objects cross this boundary.
mod audit;
mod inbox;
mod library;
mod package;
mod panel;
mod publishers;
mod saved;
mod snapshot;
mod sync;
#[cfg(test)]
mod tests;
mod updates;

pub use audit::*;
pub use inbox::*;
pub use library::*;
pub use panel::*;
pub use publishers::*;
pub use saved::*;
pub use snapshot::{Device, Home, PairPrompt};
use std::{path::PathBuf, sync::Arc, time::Duration};
pub use sync::SyncOffer;
use synra_host::{Host, HostConfig, Network, PairingAction, Profile};
pub use updates::Updates;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error, PartialEq)]
pub enum MobileError {
    #[error("profile not available")]
    Profile,
    #[error("profile already in use")]
    InUse,
    #[error("host startup failed")]
    Start,
    #[error("host shutdown incomplete")]
    Shutdown,
    #[error("invalid device or request id")]
    InvalidId,
    #[error("request is no longer current")]
    Stale,
    #[error("action unavailable")]
    Unavailable,
    #[error("package could not be read or verified")]
    Package,
    #[error("attachment could not be read or saved")]
    Attachment,
    #[error("input is too large")]
    TooLarge,
    #[error("package delivery was not confirmed")]
    Delivery,
    #[error("page could not be rendered")]
    Page,
}

#[derive(uniffi::Enum)]
pub enum DeviceAction {
    Pair,
    Accept,
    Decline,
    Cancel,
    Block,
    Forget,
    Unblock,
}

#[derive(uniffi::Object)]
pub struct MobileHost {
    directory: PathBuf,
    imports: package::Imports,
    outbound: parking_lot::Mutex<Option<sync::PendingSync>>,
    host: Host,
}

#[uniffi::export]
pub fn start_mobile_host(directory: String) -> Result<Arc<MobileHost>, MobileError> {
    let path = PathBuf::from(directory);
    if !path.is_absolute() {
        return Err(MobileError::Profile);
    }
    MobileHost::start(path, Network::Lan)
}

impl MobileHost {
    fn start(directory: PathBuf, network: Network) -> Result<Arc<Self>, MobileError> {
        let imports = package::Imports::new(directory.join("mobile-imports"));
        let mut profile = Profile::claim(HostConfig {
            directory: directory.clone(),
            network,
            display_name: None,
        })
        .map_err(|_| MobileError::Profile)?
        .ok_or(MobileError::InUse)?;
        imports.clear_abandoned()?;
        let host = profile.start().map_err(|_| MobileError::Start)?;
        Ok(Arc::new(Self {
            host,
            directory,
            imports,
            outbound: Default::default(),
        }))
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn snapshot(&self) -> Home {
        Home::from(self.host.snapshot().as_ref())
    }

    pub fn subscribe(&self) -> Arc<Updates> {
        Arc::new(Updates::new(self.host.subscribe()))
    }

    /// An incoming decision uses the local request ID. A device ID alone
    /// cannot acknowledge a new prompt from the same peer.
    pub fn device_action(
        &self,
        epoch: String,
        action: DeviceAction,
        id: String,
    ) -> Result<(), MobileError> {
        if self.host.snapshot().epoch.to_string() != epoch {
            return Err(MobileError::Stale);
        }
        let device = || id.parse().map_err(|_| MobileError::InvalidId);
        let request = || id.parse().map_err(|_| MobileError::InvalidId);
        let command = match action {
            DeviceAction::Pair => PairingAction::Start(device()?),
            DeviceAction::Accept => PairingAction::Accept(request()?),
            DeviceAction::Decline => PairingAction::Decline(request()?),
            DeviceAction::Cancel => PairingAction::Cancel(request()?),
            DeviceAction::Block => PairingAction::Block(request()?),
            DeviceAction::Forget => PairingAction::Forget(device()?),
            DeviceAction::Unblock => PairingAction::Unblock(device()?),
        };
        self.host
            .pairing(command)
            .map_err(|_| MobileError::Unavailable)
    }

    /// Call on an IO worker when the process owner releases its host.
    pub fn shutdown(&self) -> Result<(), MobileError> {
        self.imports.close();
        self.outbound.lock().take();
        self.host
            .shutdown(Duration::from_secs(8))
            .map_err(|_| MobileError::Shutdown)
    }
}
