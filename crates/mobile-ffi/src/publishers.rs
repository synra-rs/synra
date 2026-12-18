//! Publisher records survive uninstall. Only the host can change the trust store.
use super::{MobileError, MobileHost};
use synra_host::{KeyDecision, PluginAction, SigningKey};

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublisherTrust {
    Seen,
    Trusted,
    Revoked,
}

impl From<KeyDecision> for PublisherTrust {
    fn from(value: KeyDecision) -> Self {
        match value {
            KeyDecision::Seen => Self::Seen,
            KeyDecision::Trusted => Self::Trusted,
            KeyDecision::Revoked => Self::Revoked,
        }
    }
}

impl From<PublisherTrust> for KeyDecision {
    fn from(value: PublisherTrust) -> Self {
        match value {
            PublisherTrust::Seen => Self::Seen,
            PublisherTrust::Trusted => Self::Trusted,
            PublisherTrust::Revoked => Self::Revoked,
        }
    }
}

#[derive(uniffi::Record, Clone, PartialEq, Eq)]
pub struct PublisherKey {
    pub publisher: String,
    pub fingerprint: String,
    pub trust: PublisherTrust,
}

impl From<&SigningKey> for PublisherKey {
    fn from(key: &SigningKey) -> Self {
        Self {
            publisher: key.publisher.clone(),
            fingerprint: key.fingerprint.clone(),
            trust: key.decision.into(),
        }
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn decide_publisher(
        &self,
        request: String,
        expected: PublisherKey,
        next: PublisherTrust,
    ) -> Result<(), MobileError> {
        let state = self.host.snapshot();
        let catalog = &state.plugins;
        if !catalog.ready
            || catalog.review.is_some()
            || catalog.publisher_request.to_string() != request
        {
            return Err(MobileError::Stale);
        }
        let key = SigningKey {
            publisher: expected.publisher,
            fingerprint: expected.fingerprint,
            decision: expected.trust.into(),
        };
        if !catalog.publishers.contains(&key) {
            return Err(MobileError::Stale);
        }
        // The worker rechecks the publication and the original decision at write time.
        self.host
            .manage_plugin(PluginAction::Publisher(
                catalog.publisher_request,
                key,
                next.into(),
            ))
            .map_err(|_| MobileError::Unavailable)
    }
}
