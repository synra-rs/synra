//! Reuse verified parses, never authorization decisions.
use std::rc::Rc;

use anyhow::{Context, Result, ensure};
use synra_plugin_api::Manifest;
use synra_protocol::PluginId;

use super::{Manager, source::DisplaySource};

pub(super) struct Cached {
    pub(super) data: Rc<Parsed>,
    pub(super) source: DisplaySource,
}

pub(in crate::live::plugins) struct Parsed {
    pub(in crate::live::plugins) manifest: Manifest,
    pub(in crate::live::plugins) text: String,
    pub(super) digest: String,
}

impl Cached {
    pub(super) fn read(
        previous: Option<Self>,
        id: &PluginId,
        version: &str,
        text: String,
    ) -> Result<Self> {
        if let Some(old) = previous
            && old.data.manifest.id == *id
            && old.data.manifest.version == version
            && old.data.text == text
        {
            return Ok(old);
        }
        let manifest = Manifest::from_json(&text)?;
        ensure!(
            manifest.id == *id && manifest.version == version,
            "插件与清单不一致"
        );
        let digest = synra_plugin_api::manifest_digest(&text);
        Ok(Self {
            data: Rc::new(Parsed {
                manifest,
                text,
                digest,
            }),
            source: Default::default(),
        })
    }
}

impl Manager {
    pub(in crate::live::plugins) fn manifest(
        &self,
        id: &PluginId,
        version: &str,
    ) -> Result<Rc<Parsed>> {
        let text = self
            .db
            .active_plugin_manifest(id.as_str(), version)?
            .context("找不到安装清单")?;
        let mut entries = self.manifests.0.borrow_mut();
        let cached = Cached::read(entries.remove(id), id, version, text)?;
        let data = Rc::clone(&cached.data);
        entries.insert(id.clone(), cached);
        Ok(data)
    }
}
