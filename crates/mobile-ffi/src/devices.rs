//! Device management always refers to the session the user actually saw.
use super::{Device, MobileError, MobileHost};
use synra_host::{
    PairingAction,
    directory::{Group, SeenHistory},
};

#[derive(uniffi::Enum)]
pub enum DeviceAction {
    Pair,
    Accept,
    Decline,
    Cancel,
    Block,
}

impl MobileHost {
    fn require_session(&self, epoch: &str) -> Result<(), MobileError> {
        if self.host.snapshot().epoch.to_string() != epoch {
            return Err(MobileError::Stale);
        }
        Ok(())
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn rename_device(
        &self,
        epoch: String,
        baseline: String,
        name: String,
    ) -> Result<String, MobileError> {
        self.require_session(&epoch)?;
        if self.host.snapshot().local_name != baseline {
            return Err(MobileError::Stale);
        }
        // Host rechecks the baseline under the same lock used for shutdown.
        self.host
            .rename(&baseline, &name)
            .map_err(|_| MobileError::Unavailable)
    }

    pub fn retry_devices(&self, epoch: String) -> Result<(), MobileError> {
        self.require_session(&epoch)?;
        self.host
            .retry_devices()
            .map_err(|_| MobileError::Unavailable)
    }

    pub fn start_scan(&self, epoch: String) -> Result<(), MobileError> {
        self.require_session(&epoch)?;
        self.host.scan().map_err(|_| MobileError::Unavailable)
    }

    pub fn cancel_scan(&self, epoch: String, request: String) -> Result<(), MobileError> {
        self.require_session(&epoch)?;
        let id = request.parse().map_err(|_| MobileError::InvalidId)?;
        self.host.cancel_scan(id).map_err(|_| MobileError::Stale)
    }

    /// The relationship comes from the confirmed row, never from a later refresh.
    pub fn remove_relationship(&self, epoch: String, device: Device) -> Result<(), MobileError> {
        self.require_session(&epoch)?;
        let peer = device.id.parse().map_err(|_| MobileError::InvalidId)?;
        let change = Group::from(device.group)
            .change()
            .ok_or(MobileError::Stale)?;
        self.host
            .remove_relationship(peer, &device.name, change)
            .map_err(|_| MobileError::Unavailable)
    }

    /// Match the entire reviewed list, even when the visible rows were filtered.
    pub fn clear_seen_history(
        &self,
        epoch: String,
        reviewed: Vec<Device>,
    ) -> Result<(), MobileError> {
        let snapshot = self.host.snapshot();
        let mut current = snapshot.seen_devices();
        let matches = reviewed.iter().all(|row| {
            Group::from(row.group) == Group::Seen
                && !row.nearby
                && current.next().is_some_and(|card| {
                    row.id == card.device_id.to_string() && row.name == card.display_name
                })
        });
        if snapshot.epoch.to_string() != epoch
            || snapshot.pairing.is_some()
            || !matches
            || current.next().is_some()
        {
            return Err(MobileError::Stale);
        }
        let history = SeenHistory::capture(&snapshot).ok_or(MobileError::Stale)?;
        self.host
            .clear_seen_history(&history)
            .map_err(|_| MobileError::Unavailable)
    }

    /// An incoming decision uses the local request ID. A device ID alone
    /// cannot acknowledge a new prompt from the same peer.
    pub fn device_action(
        &self,
        epoch: String,
        action: DeviceAction,
        id: String,
    ) -> Result<(), MobileError> {
        self.require_session(&epoch)?;
        let device = || id.parse().map_err(|_| MobileError::InvalidId);
        let request = || id.parse().map_err(|_| MobileError::InvalidId);
        let command = match action {
            DeviceAction::Pair => PairingAction::Start(device()?),
            DeviceAction::Accept => PairingAction::Accept(request()?),
            DeviceAction::Decline => PairingAction::Decline(request()?),
            DeviceAction::Cancel => PairingAction::Cancel(request()?),
            DeviceAction::Block => PairingAction::Block(request()?),
        };
        self.host
            .pairing(command)
            .map_err(|_| MobileError::Unavailable)
    }
}
