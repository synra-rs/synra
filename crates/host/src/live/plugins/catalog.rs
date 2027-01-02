use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use synra_plugin_api::Manifest;
use synra_protocol::{PluginId, RequestId};

use super::{
    Manager,
    capabilities::{Capability, requested},
};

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
        if !review.valid {
            return false;
        }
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
    pub shares_files: bool,
    pub missing_view_component: Option<&'static str>,
    pub favorite: bool,
    pub navigation: super::Navigation,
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
    pub(super) valid: bool,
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
    pub missing_view_component: Option<&'static str>,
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

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct ManifestCache(std::cell::RefCell<std::collections::HashMap<PluginId, Cached>>);

struct Cached {
    manifest: Manifest,
    text: String,
    digest: String,
}

impl Cached {
    fn read(previous: Option<Self>, id: &PluginId, version: &str, text: String) -> Result<Self> {
        if let Some(old) = previous
            && old.manifest.version == version
            && old.text == text
        {
            return Ok(old);
        }
        let (manifest, text) = parse_manifest(id, version, text)?;
        let digest = synra_plugin_api::manifest_digest(&text);
        Ok(Self {
            manifest,
            text,
            digest,
        })
    }
}

impl Manager {
    pub(super) fn manifest(&self, id: &PluginId, version: &str) -> Result<(Manifest, String)> {
        let text = self
            .db
            .active_plugin_manifest(id.as_str(), version)?
            .context("找不到安装清单")?;
        parse_manifest(id, version, text)
    }

    pub(super) fn catalog(&self, renderer: super::renderer::Renderer) -> Result<PluginLibrary> {
        let mut installed = Vec::new();
        let favorites = super::favorites::Favorites::load(&self.db)?;
        let publishers: Vec<_> = self
            .db
            .publishers()?
            .iter()
            .map(super::SigningKey::from)
            .collect();
        let rows = self.db.plugin_catalog()?;
        // Move only live, successfully validated entries into the next snapshot.
        let mut previous = self.manifests.0.take();
        let mut next = self.manifests.0.borrow_mut();
        for entry in rows {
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
                shares_files: false,
                missing_view_component: None,
                favorite: false,
                navigation: Default::default(),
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
                .and_then(|text| Cached::read(previous.remove(&id), &id, &card.version, text));
            match parsed {
                Ok(cached) => {
                    let manifest = &cached.manifest;
                    card.capabilities = requested(manifest);
                    let view = manifest.runtime.view.as_ref();
                    card.missing_view_component = renderer.missing(view);
                    card.has_view = view.is_some() && card.missing_view_component.is_none();
                    if card.has_view {
                        card.navigation = super::Navigation::resolve(manifest, renderer);
                        card.shares_files = card.navigation.shared_file.is_some();
                    }
                    for cap in &mut card.capabilities {
                        cap.granted = entry.grants.iter().any(|g| {
                            g.granted
                                && g.capability == cap.name
                                && g.manifest_digest == cached.digest
                        });
                    }
                    let lang = renderer.language.code();
                    card.title = manifest.localised_title(lang).to_owned();
                    card.description = manifest.localised_description(lang).map(str::to_owned);
                    card.publisher = manifest.publisher.id.clone();
                    next.insert(id, cached);
                }
                Err(error) => card.failure = Some(error.to_string()),
            }
            installed.push(card);
        }
        drop(next);
        // SQLite returns ID order. Hold the runtime lock only for membership checks.
        if let Some(runtime) = &self.runtime {
            let set = runtime.lock();
            for card in &mut installed {
                card.active = set.contains(&card.key.id);
            }
        }
        favorites.apply(&mut installed);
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
            review: self.pending.as_ref().map(|(card, package)| {
                let mut localized = card.clone();
                localized.valid = package.revalidate(&self.db).is_ok();
                localized.title = package
                    .manifest()
                    .localised_title(renderer.language.code())
                    .to_owned();
                localized
            }),
            error: None,
        })
    }
}
