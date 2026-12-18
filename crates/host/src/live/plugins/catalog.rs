use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use synra_plugin_api::Manifest;
use synra_protocol::{PluginId, RequestId};

use super::Manager;

#[derive(Debug, Clone, Default)]
pub struct PluginLibrary {
    pub revision: u64,
    pub ready: bool,
    pub audit_days: Option<u32>,
    pub installed: Vec<PluginCard>,
    /// A confirmation belongs to this exact publication, even across restarts.
    pub publisher_request: RequestId,
    pub sources: super::UpdateSources,
    pub policy: Option<super::UpdatePolicy>,
    pub checks: Vec<super::UpdateStatus>,
    pub publishers: Vec<super::SigningKey>,
    pub review: Option<PackageReview>,
    pub error: Option<String>,
}

impl PluginLibrary {
    /// Catalog snapshots retain the database's plugin ID order.
    pub fn find_by_id(&self, id: &str) -> Option<&PluginCard> {
        let index = self
            .installed
            .binary_search_by(|card| card.key.id.as_str().cmp(id))
            .ok()?;
        self.installed.get(index)
    }

    /// A stale review remains visible for cancellation but cannot be confirmed.
    pub fn review_is_current(&self, request: RequestId) -> bool {
        let Some(review) = self.review.as_ref().filter(|r| r.request == request) else {
            return false;
        };
        if review
            .fingerprint
            .as_deref()
            .is_some_and(|value| self.fingerprint_revoked(value))
        {
            return false;
        }
        match &review.registry {
            None => true,
            #[cfg(feature = "registry")]
            Some(RegistryReview::Stale) => false,
            #[cfg(feature = "registry")]
            Some(RegistryReview::New(sources)) => {
                sources == &self.sources && !self.installed.iter().any(|p| p.key.id == review.id)
            }
            Some(RegistryReview::Upgrade(order)) => self.checks.iter().any(|check| {
                check.order == *order
                    && check.plugin_id == review.id.as_str()
                    && check.available.as_deref() == Some(&review.version)
            }),
        }
    }

    pub fn fingerprint_revoked(&self, fingerprint: &str) -> bool {
        self.publishers.iter().any(|key| {
            key.fingerprint == fingerprint && key.decision == super::KeyDecision::Revoked
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginKey {
    pub id: PluginId,
    pub revision: i64,
}

#[derive(Debug, Clone)]
pub struct Capability {
    pub name: String,
    pub optional: bool,
    pub kind: CapabilityKind,
    pub reason: Option<String>,
    pub granted: bool,
}

/// The native handler set, independent of the guest's declared capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityKind {
    ReadLocal,
    WriteLocal,
    LocalStorage,
    Devices,
    WatchDevices,
    Send,
    SendFile,
    ControlPointer,
    Input,
    ReadTransfer,
    Emit,
    Subscribe,
    Log,
    Unavailable,
}

impl CapabilityKind {
    pub(super) fn for_name(name: &str) -> Self {
        match name {
            "file:transfer:send" => Self::SendFile,
            "platform:control-pointer" if synra_platform::pointer::supported() => {
                Self::ControlPointer
            }
            "file:transfer:read" => Self::ReadTransfer,
            "storage:local:read" => Self::ReadLocal,
            "storage:local:write" => Self::WriteLocal,
            "storage:local:*" => Self::LocalStorage,
            "device:input" if cfg!(target_os = "android") => Self::Input,
            "device:list" => Self::Devices,
            "event:subscribe:_synra.device.changed" => Self::WatchDevices,
            name if name.starts_with("device:send:") => Self::Send,
            name if name.starts_with("event:emit:_plugin.") => Self::Emit,
            name if name.starts_with("event:subscribe:_plugin.") => Self::Subscribe,
            name if name.starts_with("log:") => Self::Log,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginCard {
    pub key: PluginKey,
    pub description: Option<String>,
    pub title: String,
    pub version: String,
    pub source: Option<String>,
    pub directory: PathBuf,
    pub signer: Option<super::SigningKey>,
    pub publisher: String,
    pub approved: bool,
    pub enabled: bool,
    pub active: bool,
    pub has_view: bool,
    pub favorite: bool,
    pub capabilities: Vec<Capability>,
    pub failure: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) enum RegistryReview {
    #[cfg(feature = "registry")]
    New(super::UpdateSources),
    #[cfg(feature = "registry")]
    Stale,
    #[cfg_attr(not(feature = "registry"), allow(dead_code))]
    Upgrade(synra_store::PluginUpdateOrder),
}

#[derive(Debug, Clone)]
pub struct PackageReview {
    pub request: RequestId,
    pub(super) incoming: Option<super::super::transfers::IncomingBundle>,
    pub source: String,
    pub(super) registry: Option<RegistryReview>,
    pub id: PluginId,
    pub title: String,
    pub version: String,
    pub previous: Option<String>,
    pub publisher: String,
    pub fingerprint: Option<String>,
    pub capabilities: Vec<Capability>,
    pub warnings: Vec<String>,
}

pub(super) fn requested(manifest: &Manifest) -> Vec<Capability> {
    manifest
        .capabilities
        .iter()
        .map(|cap| Capability {
            name: cap.cap.clone(),
            optional: cap.optional,
            kind: CapabilityKind::for_name(&cap.cap),
            reason: cap.reason.clone(),
            granted: false,
        })
        .collect()
}

fn source(path: &Path) -> Option<String> {
    let note = synra_core::install::read_document(path.join("source.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&note).ok()?;
    if let Some(url) = value.get("registry").and_then(|v| v.as_str()) {
        return Some(if value.get("kind")?.as_str()? == "static" {
            format!("static:{url}")
        } else {
            url.to_owned()
        });
    }
    value.get("path")?.as_str().map(str::to_owned)
}

fn parse_manifest(id: &PluginId, version: &str, text: String) -> Result<(Manifest, String)> {
    let manifest = Manifest::from_json(&text)?;
    anyhow::ensure!(
        manifest.id == *id && manifest.version == version,
        "插件与清单不一致"
    );
    Ok((manifest, text))
}

impl Manager {
    pub(super) fn manifest(&self, id: &PluginId, version: &str) -> Result<(Manifest, String)> {
        let text = self
            .db
            .active_plugin_manifest(id.as_str(), version)?
            .context("找不到安装清单")?;
        parse_manifest(id, version, text)
    }

    pub(super) fn catalog(&self) -> Result<PluginLibrary> {
        let mut installed = Vec::new();
        let favorites = super::favorites::Favorites::load(&self.db)?;
        let publishers: Vec<_> = self
            .db
            .publishers()?
            .iter()
            .map(super::SigningKey::from)
            .collect();
        for entry in self.db.plugin_catalog()? {
            let row = entry.plugin;
            let id = PluginId::try_from(row.plugin_id.clone())?;
            let directory = self.root.join(synra_store::sanitise_component(id.as_str()));
            let mut card = PluginCard {
                key: PluginKey {
                    id: id.clone(),
                    revision: entry.revision,
                },
                title: row.plugin_id,
                description: None,
                version: String::new(),
                source: source(&directory),
                directory,
                signer: None,
                publisher: String::new(),
                approved: row.trusted,
                enabled: row.enabled,
                has_view: false,
                favorite: false,
                active: false,
                capabilities: Vec::new(),
                failure: self.failures.get(&id).cloned(),
            };
            if let Some(version) = entry.version {
                card.signer = super::SigningKey::read(&publishers, &version);
                card.version = version.version;
            }
            let parsed = entry
                .manifest
                .context("找不到安装清单")
                .and_then(|text| parse_manifest(&id, &card.version, text));
            match parsed {
                Ok((manifest, text)) => {
                    let digest = synra_plugin_api::manifest_digest(&text);
                    card.capabilities = requested(&manifest);
                    card.has_view = manifest.runtime.view.is_some();
                    card.favorite = card.has_view && favorites.contains(id.as_str());
                    for cap in &mut card.capabilities {
                        cap.granted = entry.grants.iter().any(|g| {
                            g.granted && g.capability == cap.name && g.manifest_digest == digest
                        });
                    }
                    card.title = manifest.title;
                    card.description = manifest.description;
                    card.publisher = manifest.publisher.id;
                }
                Err(error) => card.failure = Some(error.to_string()),
            }
            installed.push(card);
        }
        // SQLite returns ID order. Hold the runtime lock only for membership checks.
        if let Some(runtime) = &self.runtime {
            let set = runtime.lock();
            for card in &mut installed {
                card.active = set.contains(&card.key.id);
            }
        }
        Ok(PluginLibrary {
            revision: 0,
            ready: true,
            audit_days: self.audit.days,
            installed,
            publisher_request: RequestId::new(),
            sources: super::UpdateSources::load(&self.db)?,
            policy: synra_core::plugin_updates::configured_policy(&self.db),
            checks: super::UpdateStatus::load(&self.db)?,
            publishers,
            review: self.pending.as_ref().map(|(card, _)| card.clone()),
            error: None,
        })
    }
}
