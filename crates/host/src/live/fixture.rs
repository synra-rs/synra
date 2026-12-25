//! Drive the real transfer protocol from a test peer, with no production file picker.
mod signed;
pub use signed::{published_fixture, signed_fixture};

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use synra_core::{PeerLink, SendOptions, TransferSender, dial_peer, reading_millis, send_prepared};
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
    let mut manifest: serde_json::Value = serde_json::from_str(&watched_manifest("navigation")?)?;
    manifest["contributes"] = serde_json::json!({
        "home.actions": [{
            "id": "count", "title": "Counter", "platforms": ["desktop"],
            "icon": "application", "command": "open", "defaultVisible": true
        }],
        "plugin.actions": [{
            "id": "files", "title": "Files", "platforms": ["desktop"],
            "icon": "folder", "command": "plugin.invoke", "binding": "increment"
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

    pub(super) fn fixture_push(&self, peer: DeviceId) -> Result<PeerLink> {
        let events = self
            .running
            .lock()
            .as_ref()
            .context("sender stopped")?
            .state
            .events
            .clone();
        self.fixture_link(peer)?
            .open_file_push(&events)
            .map_err(anyhow::Error::msg)
    }

    /// Install an inert receiver through normal review and consent in a smoke profile.
    pub fn install_receiver_fixture(&self, root: &Path) -> Result<()> {
        use crate::PluginAction::*;
        let id = "@acme/files";
        let cap = "file:transfer:receive";
        let package = plugin_fixture(root, id, "1.0.0", &[cap])?;
        let deadline = Instant::now() + Duration::from_secs(12);
        let wait = |predicate: fn(&crate::Snapshot) -> bool| -> Result<_> {
            loop {
                let state = self.snapshot();
                if predicate(&state) {
                    return Ok(state);
                }
                ensure!(Instant::now() < deadline, "fixture installation timed out");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        self.manage_plugin(Review(package))?;
        let state = wait(|s| s.plugins.review.is_some())?;
        let review = state.plugins.review.as_ref().unwrap();
        ensure!(review.id.as_str() == id);
        self.manage_plugin(Install(review.request))?;
        let state = wait(|s| s.plugins.find_by_id("@acme/files").is_some())?;
        self.manage_plugin(Consent(
            state.plugins.find_by_id(id).unwrap().key.clone(),
            vec![cap.into()],
        ))?;
        let state = wait(|s| {
            s.plugins
                .find_by_id("@acme/files")
                .is_some_and(|p| p.approved)
        })?;
        self.manage_plugin(Enable(state.plugins.find_by_id(id).unwrap().key.clone()))?;
        wait(|s| {
            s.plugins
                .find_by_id("@acme/files")
                .is_some_and(|p| p.active)
        })?;
        Ok(())
    }

    pub fn send_loopback_fixture(&self, peer: DeviceId, path: &Path) -> Result<()> {
        self.send_plugin_fixture(peer, path, "@acme/files")
    }

    pub fn send_plugin_fixture(&self, peer: DeviceId, path: &Path, plugin: &str) -> Result<()> {
        let mut link = self.fixture_push(peer)?;
        let mut sender = sender_for(path, plugin)?;
        let options = SendOptions::new(
            TraceId::new(),
            now_ms(),
            Instant::now() + Duration::from_secs(12),
        );
        send_prepared(&mut link, &mut sender, options, || false, |_| {})?;
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn fixture_sender(path: &Path) -> Result<TransferSender> {
    sender_for(path, "@acme/files")
}

fn sender_for(path: &Path, plugin: &str) -> Result<TransferSender> {
    let source = std::fs::File::open(path)?;
    let size = source.metadata()?.len();
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("missing name")?;
    Ok(TransferSender::from_selection(
        source,
        name,
        size,
        synra_protocol::PluginId::parse(plugin)?,
        || false,
    )?)
}
