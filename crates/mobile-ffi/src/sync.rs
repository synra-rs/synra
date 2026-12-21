//! The UI gets an expiring description and an opaque, single-use decision token.
//! The actual target, authority and optional page lease remain in the host plan.
use crate::{ExtensionKey, MobileError, MobileHost};
use synra_host::{PluginSyncPlan, RequestId, SyncFailure};

#[derive(uniffi::Record)]
pub struct SyncOffer {
    pub token: String,
    pub plugin_id: String,
    pub version: String,
    pub peer_id: String,
    pub peer_name: String,
    pub remaining_ms: u64,
}

#[derive(uniffi::Enum, Debug, PartialEq, Eq)]
pub enum SendProblem {
    Unavailable,
    Offline,
    Renamed,
    SourceChanged,
    Expired,
}

impl From<synra_host::SendIssue> for SendProblem {
    fn from(value: synra_host::SendIssue) -> Self {
        use synra_host::SendIssue::*;
        match value {
            Unavailable => Self::Unavailable,
            Offline => Self::Offline,
            Renamed => Self::Renamed,
            SourceChanged => Self::SourceChanged,
            Expired => Self::Expired,
        }
    }
}

pub(crate) struct PendingSync {
    token: String,
    plan: PluginSyncPlan,
}

impl PendingSync {
    pub(crate) fn new(plan: PluginSyncPlan) -> Self {
        Self {
            token: RequestId::new().to_string(),
            plan,
        }
    }

    pub(crate) fn offer(&self) -> SyncOffer {
        SyncOffer {
            token: self.token.clone(),
            plugin_id: self.plan.key().id.to_string(),
            version: self.plan.version().to_owned(),
            peer_id: self.plan.target().to_string(),
            peer_name: self.plan.device_name().to_owned(),
            remaining_ms: self.plan.remaining().as_millis() as u64,
        }
    }

    pub(crate) fn claim(slot: &mut Option<Self>, token: &str) -> Result<Self, MobileError> {
        slot.take_if(|pending| pending.token == token)
            .ok_or(MobileError::Stale)
    }

    pub(crate) fn issue(
        &self,
        token: &str,
        snapshot: &synra_host::Snapshot,
    ) -> Option<SendProblem> {
        if self.token != token {
            return Some(SendProblem::Expired);
        }
        self.plan.issue(snapshot).map(Into::into)
    }

    pub(crate) fn decide(
        self,
        send: bool,
        host: Option<&synra_host::Host>,
    ) -> Result<(), MobileError> {
        if send {
            let host = host.ok_or(MobileError::Stale)?;
            if self.plan.issue(&host.snapshot()).is_some() {
                return Err(MobileError::SyncNotSent);
            }
            self.plan.confirm().map_err(|failure| match failure {
                SyncFailure::NotSent => MobileError::SyncNotSent,
                SyncFailure::Stopped => MobileError::SyncStopped,
                SyncFailure::PeerDeclined => MobileError::SyncDeclined,
                SyncFailure::Unconfirmed => MobileError::Delivery,
            })?;
        }
        Ok(())
    }
}

#[uniffi::export]
impl MobileHost {
    /// Perform a read-only check on a paired peer from an IO thread.
    pub fn prepare_sync(&self, key: ExtensionKey, peer: String) -> Result<SyncOffer, MobileError> {
        let peer = peer.parse().map_err(|_| MobileError::InvalidId)?;
        let plan = self
            .host
            .plan_sync_to(self.resolve(&key)?, peer)
            .map_err(|_| MobileError::Unavailable)?;
        let pending = PendingSync::new(plan);
        let offer = pending.offer();
        *self.outbound.lock() = Some(pending);
        Ok(offer)
    }

    pub fn sync_problem(&self, token: String) -> Option<SendProblem> {
        let snapshot = self.host.snapshot();
        match self.outbound.lock().as_ref() {
            Some(pending) => pending.issue(&token, &snapshot),
            None => Some(SendProblem::Expired),
        }
    }

    /// May block while awaiting remote approval. No mutex guards cross the send.
    pub fn decide_sync(&self, token: String, send: bool) -> Result<(), MobileError> {
        let pending = PendingSync::claim(&mut self.outbound.lock(), &token)?;
        pending.decide(send, Some(&self.host))
    }
}
