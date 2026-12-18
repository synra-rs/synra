//! Only an explicit search contacts the selected registries. Index data is untrusted.
use anyhow::{Context, Result, bail, ensure};
use synra_plugin_api::manifest::PluginVersion;
use synra_protocol::PluginId;
use synra_registry::{RegistryKind, RegistrySource};

use super::{Host, UpdateSources, check};

const PAGE: usize = 20;
const MAX_ROWS: usize = 100;

#[derive(Clone, Debug)]
pub struct Listing {
    pub(super) id: PluginId,
    pub(super) version: String,
    pub(super) sources: UpdateSources,
    pub(super) source: RegistrySource,
}

impl Listing {
    pub fn id(&self) -> &str {
        self.id.as_str()
    }

    pub fn version(&self) -> &str {
        &self.version
    }
}

#[derive(Clone, Debug)]
pub struct Discovery {
    query: String,
    source: RegistrySource,
    sources: UpdateSources,
    items: Vec<Listing>,
    next: Option<usize>,
}

impl Discovery {
    pub const LIMIT: usize = 256;

    pub fn matches(&self, query: &str, sources: &UpdateSources) -> bool {
        self.query == query.trim() && self.sources == *sources
    }

    pub fn source(&self) -> &str {
        self.source.url()
    }

    pub fn items(&self) -> &[Listing] {
        &self.items
    }

    pub fn has_more(&self) -> bool {
        self.next.is_some()
    }

    fn append(&mut self, objects: &[serde_json::Value], offset: usize) {
        // Advance by raw rows, even when a registry returns malformed or duplicate entries.
        self.next = (objects.len() >= PAGE && offset + PAGE < MAX_ROWS).then_some(offset + PAGE);
        for object in objects.iter().take(PAGE) {
            let package = &object["package"];
            let Some(id) = package["name"]
                .as_str()
                .and_then(|s| PluginId::parse(s).ok())
            else {
                continue;
            };
            let Some(version) = package["version"].as_str() else {
                continue;
            };
            if version.len() > 128
                || PluginVersion::parse(version).is_err()
                || self.items.iter().any(|item| item.id == id)
            {
                continue;
            }
            self.items.push(Listing {
                id,
                version: version.to_owned(),
                sources: self.sources.clone(),
                source: self.source.clone(),
            });
        }
    }
}

impl UpdateSources {
    pub fn supports_keywords(&self) -> bool {
        // The normalized display text already distinguishes static sources.
        self.text().is_some_and(|urls| {
            urls.split_whitespace()
                .any(|url| !url.starts_with("static:"))
        })
    }
}

impl Host {
    /// Fetch metadata on a background executor. No archive, profile lease or plugin queue involved.
    pub fn discover_plugins(
        &self,
        sources: &UpdateSources,
        query: &str,
        previous: Option<&Discovery>,
    ) -> Result<Discovery> {
        let _permit = self.checking.try_lock().context("正在读取插件来源")?;
        let query = query.trim();
        ensure!(
            query.len() <= Discovery::LIMIT && !query.chars().any(char::is_control),
            "无效查询"
        );
        if let Ok(id) = PluginId::parse(query) {
            ensure!(previous.is_none(), "完整 ID 不支持分页");
            let (source, document) = check::read(self, sources, &id, None, None, &|| false)?;
            let version = document.select(None)?.version.clone();
            ensure!(version.len() <= 128, "版本过长");
            check::validate(self, sources, None)?;
            return Ok(Discovery {
                query: query.to_owned(),
                source: source.clone(),
                sources: sources.clone(),
                items: vec![Listing {
                    id,
                    version,
                    sources: sources.clone(),
                    source,
                }],
                next: None,
            });
        }
        let offset = match previous {
            Some(page) => {
                ensure!(page.matches(query, sources), "查询或来源已变化");
                page.next.context("没有下一页")?
            }
            None => 0,
        };
        let config = sources.parse()?;
        let terms = format!("keywords:synra-plugin {query}");
        for base in config.sources().iter().filter(|base| {
            base.kind() == RegistryKind::Npm && previous.is_none_or(|page| page.source == **base)
        }) {
            check::validate(self, sources, None)?;
            let mut url = url::Url::parse(base.url())?.join("/-/v1/search")?;
            url.query_pairs_mut()
                .append_pair("text", terms.trim_end())
                .append_pair("size", &PAGE.to_string())
                .append_pair("from", &offset.to_string());
            let Ok(response) = check::fetch(self, base, url.into(), 1024 * 1024, &|| false) else {
                continue;
            };
            match response.status {
                200..=299 => (),
                404 | 408 | 429 | 500..=599 => continue,
                status => bail!("HTTP {status}"),
            }
            let Ok(value) = serde_json::from_slice::<serde_json::Value>(&response.body) else {
                continue;
            };
            let Some(rows) = value["objects"].as_array() else {
                continue;
            };
            check::validate(self, sources, None)?;
            let mut page = previous.cloned().unwrap_or_else(|| Discovery {
                query: query.to_owned(),
                source: base.clone(),
                sources: sources.clone(),
                items: Vec::new(),
                next: None,
            });
            page.append(rows, offset);
            return Ok(page);
        }
        bail!("搜索不可用，请检查来源或输入完整插件 ID")
    }
}
