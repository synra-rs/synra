//! Opt-in end-to-end measurements. Includes card projection and source-file lookups.
use super::{Manager, audit};
use crate::live::diagnostics::Journal;
use anyhow::Result;
use std::time::Instant;
use synra_store::{SynraDb, sqlite::PluginVersionRecord};

#[test]
#[ignore = "manual catalog timing on a warmed profile"]
fn catalog_scaling() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = SynraDb::open(&root.path().join("catalog.db"))?;
    db.migrate()?;
    let manager = Manager {
        audit: audit::Trail::new(&db, Journal::new()),
        views: Default::default(),
        pages: Default::default(),
        next_page: 0,
        db,
        root: root.path().join("plugins"),
        runtime: None,
        pending: None,
        failures: Default::default(),
        manifests: Default::default(),
    };
    let mut installed = 0;
    for count in [10, 100, 500] {
        for index in installed..count {
            let id = format!("@bench/plugin-{index}");
            let manifest = serde_json::json!({
                "id": id, "version": "1.0.0", "title": id,
                "publisher": {"id":"@bench"}, "sdk": {"min":"0.1.0"},
                "wit":synra_plugin_host::host_world(),
                "capabilities": [{"cap":"device:list"}],
                "runtime": {"headless":{"artifact":"plugin.wasm","stateful":false}}
            });
            manager.db.register_plugin(&PluginVersionRecord {
                plugin_id: &id,
                version: "1.0.0",
                artifact: "plugin.wasm",
                digest: "unused",
                manifest: &manifest.to_string(),
                ..Default::default()
            })?;
            let path = manager.root.join(synra_store::sanitise_component(&id));
            std::fs::create_dir_all(&path)?;
            std::fs::write(path.join("source.json"), br#"{"path":"local.synra"}"#)?;
        }
        installed = count;
        let catalog = manager.catalog(super::renderer::Renderer::desktop())?;
        assert_eq!(catalog.installed.len(), count);
        for card in catalog.installed.iter() {
            assert_eq!(card.source.as_deref(), Some("local.synra"));
            assert!(card.failure.is_none(), "{:?}", card.failure);
            assert_eq!(card.capabilities.len(), 1);
        }
        let mut samples = Vec::new();
        for _ in 0..21 {
            let start = Instant::now();
            let result = manager.catalog(super::renderer::Renderer::desktop())?;
            samples.push(start.elapsed().as_micros());
            assert_eq!(result.installed.len(), count);
        }
        samples.sort_unstable();
        println!(
            "catalog n={count} median_us={} p95_us={}",
            samples[10], samples[19]
        );
    }
    Ok(())
}
