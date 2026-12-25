//! Project only reviewable data. Paths, engine handles and action bindings stay in Rust.
use super::{MobileError, MobileHost, PublisherKey};
use synra_host::{Capability, CapabilityKind, PluginAction, PluginKey};

#[derive(uniffi::Record, Clone)]
pub struct ExtensionKey {
    pub epoch: String,
    pub id: String,
    pub revision: i64,
}

#[derive(uniffi::Record)]
pub struct Permission {
    pub name: String,
    pub description: String,
    pub reason: Option<String>,
    pub optional: bool,
    pub available: bool,
    pub granted: bool,
}

#[derive(uniffi::Enum, Debug, PartialEq, Eq)]
pub enum ExtensionStatus {
    Running,
    Failed,
    Paused,
    Disabled,
    Pending,
}

impl From<synra_host::PluginStatus> for ExtensionStatus {
    fn from(status: synra_host::PluginStatus) -> Self {
        use synra_host::PluginStatus::*;
        match status {
            Running => Self::Running,
            Failed => Self::Failed,
            Paused => Self::Paused,
            Disabled => Self::Disabled,
            Pending => Self::Pending,
        }
    }
}

#[derive(uniffi::Record)]
pub struct ExtensionControls {
    pub open: bool,
    pub sync: bool,
    pub enable: bool,
    pub disable: bool,
    pub remove: bool,
    pub revoked: bool,
}

impl From<synra_host::PluginControls> for ExtensionControls {
    fn from(c: synra_host::PluginControls) -> Self {
        Self {
            open: c.open,
            sync: c.sync,
            enable: c.enable,
            disable: c.disable,
            remove: c.remove,
            revoked: c.revoked,
        }
    }
}

#[derive(uniffi::Enum)]
pub enum ShortcutIcon {
    Application,
    ArrowLeftRight,
    Folder,
    Keyboard,
}

#[derive(uniffi::Record)]
pub struct Shortcut {
    pub id: String,
    pub title: String,
    pub icon: ShortcutIcon,
}

impl From<&synra_host::Shortcut> for Shortcut {
    fn from(entry: &synra_host::Shortcut) -> Self {
        use synra_host::ActionIcon;
        Self {
            id: entry.id.clone(),
            title: entry.title.clone(),
            icon: match entry.icon {
                ActionIcon::Application => ShortcutIcon::Application,
                ActionIcon::ArrowLeftRight => ShortcutIcon::ArrowLeftRight,
                ActionIcon::Folder => ShortcutIcon::Folder,
                ActionIcon::Keyboard => ShortcutIcon::Keyboard,
            },
        }
    }
}

#[derive(uniffi::Record)]
pub struct Extension {
    pub key: ExtensionKey,
    pub title: String,
    pub version: String,
    pub publisher: String,
    pub fingerprint: Option<String>,
    pub approved: bool,
    pub enabled: bool,
    pub active: bool,
    pub has_view: bool,
    pub shares_files: bool,
    pub home_action: Option<Shortcut>,
    pub toolbar_action: Option<Shortcut>,
    pub home_position: Option<u32>,
    pub status: ExtensionStatus,
    pub controls: ExtensionControls,
    pub missing_component: Option<String>,
    pub permissions: Vec<Permission>,
}

#[derive(uniffi::Record)]
pub struct Review {
    pub current: bool,
    pub missing_required: bool,
    pub missing_component: Option<String>,
    pub token: String,
    pub id: String,
    pub title: String,
    pub version: String,
    pub previous: Option<String>,
    pub publisher: String,
    pub fingerprint: Option<String>,
    pub permissions: Vec<Permission>,
    pub warnings: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct PluginCatalog {
    pub publisher_request: String,
    pub publishers: Vec<PublisherKey>,
    pub audit_days: Option<u32>,
    pub revision: u64,
    pub ready: bool,
    pub failed: bool,
    pub installed: Vec<Extension>,
    pub review: Option<Review>,
}

fn permissions(caps: &[Capability]) -> Vec<Permission> {
    caps.iter()
        .map(|cap| Permission {
            name: cap.name.clone(),
            description: cap.description(synra_host::Language::Chinese).into(),
            reason: cap.reason.clone(),
            optional: cap.optional,
            granted: cap.granted,
            available: cap.kind != CapabilityKind::Unavailable,
        })
        .collect()
}

#[derive(uniffi::Enum)]
pub enum ExtensionAction {
    Favorite { selected: bool },
    MoveFavorite { earlier: bool },
    Consent { grants: Vec<String> },
    Enable,
    Disable,
    Revoke,
    Remove,
}

impl MobileHost {
    pub(crate) fn resolve(&self, key: &ExtensionKey) -> Result<PluginKey, MobileError> {
        let state = self.host.snapshot();
        if key.epoch != state.epoch.to_string() {
            return Err(MobileError::Stale);
        }
        state
            .plugins
            .find_by_id(&key.id)
            .filter(|p| p.key.revision == key.revision)
            .map(|p| p.key.clone())
            .ok_or(MobileError::Stale)
    }
}

impl From<&synra_host::Snapshot> for PluginCatalog {
    fn from(state: &synra_host::Snapshot) -> Self {
        let lib = &state.plugins;
        PluginCatalog {
            publisher_request: lib.publisher_request.to_string(),
            publishers: lib.publishers.iter().map(PublisherKey::from).collect(),
            audit_days: lib.audit_days,
            revision: lib.revision,
            ready: lib.ready,
            failed: lib.error.is_some(),
            installed: lib
                .installed
                .iter()
                .map(|p| Extension {
                    key: ExtensionKey {
                        epoch: state.epoch.to_string(),
                        id: p.key.id.to_string(),
                        revision: p.key.revision,
                    },
                    title: p.title.clone(),
                    version: p.version.clone(),
                    publisher: p.publisher.clone(),
                    fingerprint: p.signer.as_ref().map(|s| s.fingerprint.clone()),
                    approved: p.approved,
                    enabled: p.enabled,
                    active: p.active,
                    has_view: p.has_view,
                    shares_files: p.shares_files,
                    home_action: p.navigation.home.as_ref().map(Shortcut::from),
                    toolbar_action: p.navigation.toolbar.as_ref().map(Shortcut::from),
                    home_position: p.navigation.position,
                    status: p.status().into(),
                    controls: lib.controls(p).into(),
                    missing_component: p.missing_view_component.map(str::to_owned),
                    permissions: permissions(&p.capabilities),
                })
                .collect(),
            review: lib.review.as_ref().map(|p| Review {
                current: lib.review_is_current(p.request),
                missing_required: p.missing_required_capability(),
                missing_component: p.missing_view_component.map(str::to_owned),
                token: p.request.to_string(),
                id: p.id.to_string(),
                title: p.title.clone(),
                version: p.version.clone(),
                previous: p.previous.clone(),
                publisher: p.publisher.clone(),
                fingerprint: p.fingerprint.clone(),
                permissions: permissions(&p.capabilities),
                warnings: p.warnings.clone(),
            }),
        }
    }
}
#[uniffi::export]
impl MobileHost {
    pub fn library(&self) -> PluginCatalog {
        self.host.snapshot().as_ref().into()
    }

    pub fn decide_install(&self, token: String, install: bool) -> Result<(), MobileError> {
        let id = token.parse().map_err(|_| MobileError::InvalidId)?;
        let command = if install {
            PluginAction::InstallAndEnable(id)
        } else {
            PluginAction::Discard(id)
        };
        self.host
            .manage_plugin(command)
            .map_err(|_| MobileError::Stale)
    }

    pub fn manage(&self, key: ExtensionKey, action: ExtensionAction) -> Result<(), MobileError> {
        let key = self.resolve(&key)?;
        let command = match action {
            ExtensionAction::Favorite { selected } => PluginAction::Favorite(key, selected),
            ExtensionAction::MoveFavorite { earlier } => {
                PluginAction::MoveFavorite { key, earlier }
            }
            ExtensionAction::Consent { grants } => PluginAction::ConsentAndEnable(key, grants),
            ExtensionAction::Enable => PluginAction::Enable(key),
            ExtensionAction::Disable => PluginAction::Disable(key),
            ExtensionAction::Revoke => PluginAction::Revoke(key),
            ExtensionAction::Remove => PluginAction::Remove(key),
        };
        self.host
            .manage_plugin(command)
            .map_err(|_| MobileError::Unavailable)
    }
}
