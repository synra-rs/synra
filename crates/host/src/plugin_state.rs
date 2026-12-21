//! Facts for native clients. A click still runs the normal host command checks.
use crate::{CapabilityKind, PackageReview, PluginCard, PluginLibrary};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginStatus {
    Running,
    Failed,
    Paused,
    Disabled,
    Pending,
}

impl PluginStatus {
    fn from_flags(active: bool, failed: bool, enabled: bool, approved: bool) -> Self {
        if active {
            Self::Running
        } else if failed {
            Self::Failed
        } else if enabled {
            Self::Paused
        } else if approved {
            Self::Disabled
        } else {
            Self::Pending
        }
    }
}

pub struct PluginControls {
    pub open: bool,
    pub sync: bool,
    pub enable: bool,
    pub disable: bool,
    pub remove: bool,
    pub reload: bool,
    pub revoked: bool,
}

impl PluginCard {
    pub fn status(&self) -> PluginStatus {
        PluginStatus::from_flags(
            self.active,
            self.failure.is_some(),
            self.enabled,
            self.approved,
        )
    }
    pub fn can_open(&self) -> bool {
        self.active && self.has_view
    }
    pub fn can_sync(&self) -> bool {
        self.active
    }
}

impl PluginLibrary {
    pub fn controls(&self, card: &PluginCard) -> PluginControls {
        let revoked = card
            .signer
            .as_ref()
            .is_some_and(|key| self.fingerprint_revoked(&key.fingerprint));
        let authorized = card.approved && !revoked;
        PluginControls {
            open: card.can_open(),
            sync: card.can_sync(),
            enable: authorized && !card.enabled,
            disable: card.enabled,
            remove: !card.enabled,
            reload: authorized && card.enabled,
            revoked,
        }
    }
}

impl PackageReview {
    pub fn missing_required_capability(&self) -> bool {
        self.capabilities
            .iter()
            .any(|cap| !cap.optional && cap.kind == CapabilityKind::Unavailable)
    }
}

#[test]
fn plugin_status_keeps_enabled_and_running_distinct() {
    use PluginStatus::*;
    assert_eq!(PluginStatus::from_flags(true, false, true, true), Running);
    assert_eq!(PluginStatus::from_flags(false, true, true, true), Failed);
    assert_eq!(PluginStatus::from_flags(false, false, true, true), Paused);
    assert_eq!(
        PluginStatus::from_flags(false, false, false, true),
        Disabled
    );
    assert_eq!(
        PluginStatus::from_flags(false, false, false, false),
        Pending
    );
}
