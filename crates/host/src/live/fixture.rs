//! Drive the real transfer protocol from a test peer, with no production file picker.
mod signed;
pub use signed::{published_fixture, signed_fixture};

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use synra_core::{PeerLink, dial_peer, reading_millis, send_file};
use synra_protocol::{DeviceId, TraceId};
use synra_store::sqlite::now_ms;

use super::Host;

/// Build an actual WIT component and pack it through Core for native smoke tests.
pub fn plugin_fixture(
    root: &Path,
    id: &str,
    version: &str,
    caps: &[&str],
) -> Result<std::path::PathBuf> {
    let component = synra_testkit::component::inert_component().map_err(anyhow::Error::msg)?;
    package(root, id, version, caps, component)
}

pub fn storage_fixture(root: &Path, id: &str) -> Result<std::path::PathBuf> {
    let component = synra_testkit::component::storage_component().map_err(anyhow::Error::msg)?;
    package(root, id, "1.0.0", &["storage:local:write"], component)
}

pub(crate) fn watched_manifest(entry: &str) -> Result<String> {
    let mut manifest: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/roundtrip/manifest.json"
    )))?;
    manifest["runtime"]["view"]["entry"] = entry.into();
    manifest["capabilities"]
        .as_array_mut()
        .context("missing capabilities")?
        .push(serde_json::json!({"cap":"event:subscribe:_synra.device.changed"}));
    manifest["handles"]
        .as_array_mut()
        .context("missing handles")?
        .push(serde_json::json!({"event":"_synra.device.changed"}));
    Ok(manifest.to_string())
}

/// Package the SDK fixture with explicit device notifications in an isolated profile.
pub fn view_fixture(root: &Path, component: &Path, id: &str) -> Result<std::path::PathBuf> {
    // The manifest scopes event names to its plugin ID as well.
    let manifest = watched_manifest("counter")?.replace("@acme/roundtrip", id);
    package_view(root, component, &manifest)
}

pub fn navigation_fixture(root: &Path, component: &Path) -> Result<std::path::PathBuf> {
    let mut manifest: serde_json::Value = serde_json::from_str(&watched_manifest("counter")?)?;
    manifest["contributes"] = serde_json::json!({
        "home.actions": [{
            "id": "count", "title": "Counter", "platforms": ["desktop"],
            "icon": "application", "command": "open", "defaultVisible": true
        }],
        "plugin.actions": [{
            "id": "files", "title": "Files", "platforms": ["desktop"],
            "icon": "inbox", "command": "host.openInbox"
        }]
    });
    package_view(root, component, &manifest.to_string())
}

fn package_view(root: &Path, component: &Path, manifest: &str) -> Result<std::path::PathBuf> {
    let source = tempfile::tempdir_in(root)?;
    std::fs::write(source.path().join("manifest.json"), manifest)?;
    std::fs::copy(component, source.path().join("plugin.wasm"))?;
    let package = root.join("view.synra");
    synra_core::install::package_directory(source.path(), &package)
        .map_err(|error| anyhow::anyhow!("{}", error.reason))?;
    Ok(package)
}

fn package(
    root: &Path,
    id: &str,
    version: &str,
    caps: &[&str],
    component: Vec<u8>,
) -> Result<std::path::PathBuf> {
    let source = tempfile::tempdir_in(root)?;
    let caps = caps
        .iter()
        .map(|name| serde_json::json!({"cap":name}))
        .collect::<Vec<_>>();
    let manifest = serde_json::json!({
        "id":id,"version":version,"title":"激活验证","publisher":{"id":"@acme"},
        "sdk":{"min":"0.1.0"}, "wit":synra_plugin_host::host_world(),
        "capabilities":caps, "runtime":{"headless":{"artifact":"plugin.wasm","stateful":false}}
    });
    std::fs::write(source.path().join("manifest.json"), manifest.to_string())?;
    std::fs::write(source.path().join("plugin.wasm"), component)?;
    let package = root.join(format!("{}.synra", synra_protocol::RequestId::new()));
    synra_core::install::package_directory(source.path(), &package)
        .map_err(|error| anyhow::anyhow!("{}", error.reason))?;
    Ok(package)
}

impl Host {
    pub(super) fn fixture_link(&self, peer: DeviceId) -> Result<PeerLink> {
        let (config, flags, address) = {
            let live = self.running.lock();
            let state = &live.as_ref().context("sender not running")?.state;
            let kernel = state.kernel.lock();
            let address = kernel
                .recent_address(peer, now_ms())
                .context("missing peer")?;
            let (config, flags) = kernel.dialling_parts();
            (config, flags, address)
        };
        ensure!(address.ip().is_loopback(), "test peer must use loopback");
        Ok(dial_peer(&config, flags, address, peer, reading_millis(now_ms()))?.into_link())
    }

    pub fn send_loopback_fixture(&self, peer: DeviceId, path: &Path) -> Result<()> {
        let mut link = self.fixture_link(peer)?;
        send_file(
            &mut link,
            path,
            4096,
            TraceId::new(),
            now_ms(),
            Instant::now() + Duration::from_secs(12),
        )?;
        Ok(())
    }
}
