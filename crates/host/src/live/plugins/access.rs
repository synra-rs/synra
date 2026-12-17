//! Wasm calls are already gated by Core. Recheck live authority at the storage
//! boundary too. Unsupported interfaces report an explicit refusal.
use std::sync::{Arc, Weak};

use synra_capability::{Capability, CapabilitySet};
use synra_plugin_host::host_calls::{CallError, Host, PlatformAction};
use synra_protocol::PluginId;
use synra_store::{SynraDb, sqlite::now_ms};

use super::State;

pub(super) struct NativeAccess(pub(super) Weak<State>);
type Reply<T> = Result<T, CallError>;

fn unsupported<T>(name: &str) -> Reply<T> {
    Err(CallError::new(
        "unsupported",
        format!("{name} 尚未接入原生宿主"),
    ))
}

impl NativeAccess {
    fn state(&self) -> Reply<Arc<State>> {
        self.0
            .upgrade()
            .filter(|state| !state.stop.is_cancelled())
            .ok_or_else(|| CallError::new("stopped", "宿主已停止"))
    }

    fn storage<T>(
        &self,
        id: &PluginId,
        op: impl FnOnce(&SynraDb) -> Result<T, synra_store::DbError>,
    ) -> Reply<T> {
        let state = self.state()?;
        let db = state.db.lock();
        if !db.plugin_is_allowed(id.as_str()).unwrap_or(false) {
            return Err(CallError::new(CallError::CAPABILITY_DENIED, "没有运行权限"));
        }
        op(&db).map_err(|_| CallError::new("storageFailed", "插件数据读写失败"))
    }
}

impl Host for NativeAccess {
    fn sdk_version(&self) -> String {
        synra_plugin_host::SDK_VERSION.into()
    }
    fn host_kind(&self) -> String {
        "desktop".into()
    }
    fn locale(&self) -> String {
        "zh-CN".into()
    }
    fn dark_mode(&self) -> bool {
        true
    }

    fn can(&self, id: &PluginId, name: &str) -> bool {
        if super::CapabilityKind::for_name(name) == super::CapabilityKind::Unavailable {
            return false;
        }
        let Ok(capability) = Capability::parse(name) else {
            return false;
        };
        let Ok(state) = self.state() else {
            return false;
        };
        let Ok(Some(auth)) = state.db.lock().plugin_ui_snapshot(id.as_str()) else {
            return false;
        };
        if !auth.authority.permits_ui() {
            return false;
        }
        let mut grants = CapabilitySet::new();
        for row in auth.grants.into_iter().filter(|g| g.granted) {
            let _ = grants.insert_str(&row.capability);
        }
        grants.grants(&capability)
    }

    fn platform_capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    fn log(&self, id: &PluginId, level: &str, text: &str, _: Option<&str>) -> Reply<()> {
        // Guest log text and context can contain private data. Keep metadata only.
        tracing::debug!(plugin = id.as_str(), level, bytes = text.len(), "guest log");
        Ok(())
    }

    fn devices(&self) -> Vec<(String, String, String)> {
        self.state()
            .ok()
            .and_then(|s| s.db.lock().paired_devices().ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|row| row.is_usable())
            .filter_map(|row| {
                // WIT accepts a device kind, not the platform stored at pairing.
                // An unknown platform must not invalidate the entire result.
                let kind = match row.platform.as_str() {
                    "desktop" | "windows" | "macos" | "linux" => "desktop",
                    "mobile" | "android" | "ios" => "mobile",
                    "headless" => "headless",
                    _ => return None,
                };
                Some((row.device_id, row.display_name, kind.to_owned()))
            })
            .collect()
    }

    fn storage_get(&self, id: &PluginId, key: &str) -> Reply<Option<String>> {
        self.storage(id, |db| db.storage_get(id.as_str(), key))
    }
    fn storage_set(&self, id: &PluginId, key: &str, value: &str) -> Reply<()> {
        self.storage(id, |db| db.storage_set(id.as_str(), key, value, now_ms()))
    }
    fn storage_delete(&self, id: &PluginId, key: &str) -> Reply<()> {
        self.storage(id, |db| db.storage_delete(id.as_str(), key).map(|_| ()))
    }
    fn storage_keys(&self, id: &PluginId, prefix: Option<&str>) -> Reply<Vec<String>> {
        self.storage(id, |db| db.storage_keys(id.as_str(), prefix))
    }
    fn storage_used(&self, id: &PluginId) -> Reply<u64> {
        self.storage(id, |db| db.storage_used_bytes(id.as_str()))
    }

    fn event_emit(&self, id: &PluginId, event: &str, payload: &str) -> Reply<()> {
        self.state()?.events.emit_call(id, event, payload)
    }
    fn device_send(&self, id: &PluginId, target: &str, event: &str, payload: &str) -> Reply<()> {
        self.state()?.queue_event(id, target, event, payload)
    }
    fn device_broadcast(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        unsupported("device-broadcast")
    }
    fn secret_get(&self, _: &PluginId, _: &str) -> Reply<Option<String>> {
        unsupported("secret-get")
    }
    fn secret_set(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        unsupported("secret-set")
    }
    fn secret_delete(&self, _: &PluginId, _: &str) -> Reply<()> {
        unsupported("secret-delete")
    }
    fn fetch(&self, _: &PluginId, _: &str) -> Reply<String> {
        unsupported("fetch")
    }
    fn transfer_send(&self, _: &PluginId, _: &str, _: &str, _: &str) -> Reply<String> {
        unsupported("transfer-send")
    }
    fn transfer_status(&self, _: &PluginId, _: &str) -> Reply<String> {
        unsupported("transfer-status")
    }
    fn platform(&self, _: &PluginId, _: PlatformAction, _: &str) -> Reply<Option<String>> {
        unsupported("platform")
    }
    fn action_declare(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        unsupported("action-declare")
    }
    fn action_list(&self, _: &PluginId) -> Reply<String> {
        unsupported("action-list")
    }
    fn action_invoke(&self, _: &PluginId, _: &str, _: &str, _: &str) -> Reply<String> {
        unsupported("action-invoke")
    }
}
