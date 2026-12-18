//! Settings are written separately. Policy changes never persist an unfinished URL draft.
use anyhow::{Result, ensure};
use std::sync::Arc;
use synra_core::plugin_updates::{AUTO_UPDATE_KEY, REGISTRY_KEY, registry_setting};
use synra_registry::{RegistryConfig, RegistryKind};
use synra_store::{SynraDb, sqlite::now_ms};

use super::{Manager, UpdatePolicy};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct UpdateSources {
    raw: Option<Arc<str>>,
    text: Option<Arc<str>>,
}

impl std::fmt::Debug for UpdateSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateSources")
            .field("valid", &self.text.is_some())
            .finish()
    }
}

impl UpdateSources {
    pub const LIMIT: usize = 4096;

    /// None means the saved configuration needs repair. Never echo malformed input.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn from_draft(text: &str) -> Result<Self> {
        ensure!(text.len() <= Self::LIMIT, "来源列表过长");
        let urls: Vec<_> = text.split_whitespace().collect();
        let value = serde_json::to_value(urls)?;
        let config = RegistryConfig::parse(Some(&value))?;
        let text = Self::format(&config);
        ensure!(text.len() <= Self::LIMIT, "来源列表过长");
        let raw = (!text.is_empty()).then(|| Arc::from(value.to_string()));
        Ok(Self {
            raw,
            text: Some(text.into()),
        })
    }

    pub(super) fn load(db: &SynraDb) -> Result<Self> {
        let raw = registry_setting(db)?.map(Arc::from);
        let mut settings = Self { raw, text: None };
        settings.text = settings
            .parse()
            .ok()
            .map(|config| Self::format(&config))
            .filter(|text| text.len() <= Self::LIMIT)
            .map(Arc::from);
        Ok(settings)
    }

    fn format(config: &RegistryConfig) -> String {
        config
            .sources()
            .iter()
            .map(|source| match source.kind() {
                RegistryKind::Npm => source.url().to_owned(),
                RegistryKind::Static => format!("static:{}", source.url()),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(super) fn parse(&self) -> Result<RegistryConfig> {
        let value = self.raw.as_deref().map(serde_json::from_str).transpose()?;
        Ok(RegistryConfig::parse(value.as_ref())?)
    }

    #[cfg(feature = "registry")]
    pub(super) fn raw(&self) -> Option<String> {
        self.raw.as_deref().map(str::to_owned)
    }
}

#[derive(Debug, Clone)]
pub struct UpdateStatus {
    pub plugin_id: String,
    pub(super) order: synra_store::PluginUpdateOrder,
    pub checked_at_ms: i64,
    pub available: Option<String>,
    pub added: Vec<String>,
}

impl UpdateStatus {
    pub(super) fn load(db: &SynraDb) -> Result<Vec<Self>> {
        Ok(db
            .plugin_update_checks()?
            .into_iter()
            .map(Self::from)
            .collect())
    }
}

impl From<synra_store::PluginUpdateCheck> for UpdateStatus {
    fn from(row: synra_store::PluginUpdateCheck) -> Self {
        Self {
            plugin_id: row.plugin_id,
            order: row.request_order,
            checked_at_ms: row.checked_at_ms,
            available: row.available_version,
            added: row.added_capabilities,
        }
    }
}

impl Manager {
    pub(super) fn sources(&mut self, baseline: &UpdateSources, next: &UpdateSources) -> Result<()> {
        ensure!(
            UpdateSources::load(&self.db)? == *baseline,
            "插件来源已变化，请重新核对"
        );
        ensure!(next.text.is_some(), "无效来源");
        if let Some(raw) = &next.raw {
            self.db
                .set_config(REGISTRY_KEY, &serde_json::from_str(raw)?, now_ms())?;
        } else {
            self.db.unset_config(REGISTRY_KEY)?;
        }
        // Restoring a previous URL must not revive a superseded confirmation.
        #[cfg(feature = "registry")]
        if baseline != next
            && let Some((card, _)) = self.pending.as_mut()
            && matches!(card.registry, Some(super::catalog::RegistryReview::New(_)))
        {
            card.registry = Some(super::catalog::RegistryReview::Stale);
        }
        Ok(())
    }

    pub(super) fn policy(&self, policy: Option<UpdatePolicy>) -> Result<()> {
        let value = policy.map_or("never", UpdatePolicy::as_str);
        self.db
            .set_config(AUTO_UPDATE_KEY, &serde_json::json!(value), now_ms())?;
        Ok(())
    }
}
