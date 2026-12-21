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
    pub failed: bool,
    pub permissions: Vec<Permission>,
}

#[derive(uniffi::Record)]
pub struct Review {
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
            .installed
            .iter()
            .find(|p| p.key.id.as_str() == key.id && p.key.revision == key.revision)
            .map(|p| p.key.clone())
            .ok_or(MobileError::Stale)
    }
}

#[uniffi::export]
impl MobileHost {
    /// Read on a library revision change, not on every discovery tick.
    pub fn library(&self) -> PluginCatalog {
        let state = self.host.snapshot();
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
                    failed: p.failure.is_some(),
                    permissions: permissions(&p.capabilities),
                })
                .collect(),
            review: lib.review.as_ref().map(|p| Review {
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
