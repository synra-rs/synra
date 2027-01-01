//! Wasm calls are already gated by Core. Recheck live authority at the storage
//! boundary too. Unsupported interfaces report an explicit refusal.
use std::sync::{Arc, Weak};

use synra_capability::Capability;
use synra_plugin_api::DeviceTarget;
use synra_plugin_host::host_calls::{CallError, Host, PlatformAction};
use synra_protocol::{PluginId, RequestId, TransferId};
use synra_store::{SynraDb, sqlite::now_ms};

use super::State;
use crate::ReviewAction;

pub(super) struct NativeAccess(pub(super) Weak<State>);
type Reply<T> = Result<T, CallError>;

pub(in crate::live) fn permits(
    grants: &[synra_store::PluginGrantRow],
    requested: &Capability,
) -> bool {
    grants.iter().any(|row| {
        row.granted
            && Capability::parse(&row.capability).is_ok_and(|grant| grant.matches(requested))
    })
}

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
        self.0
            .upgrade()
            .map_or(super::HOST_KIND, |s| s.renderer().kind())
            .into()
    }
    fn locale(&self) -> String {
        self.0
            .upgrade()
            .map(|s| s.appearance.language())
            .unwrap_or_default()
            .code()
            .into()
    }
    fn dark_mode(&self) -> bool {
        self.0.upgrade().is_none_or(|s| s.appearance.dark())
    }

    fn can(&self, id: &PluginId, name: &str) -> bool {
        let Ok(capability) = Capability::parse(name) else {
            return false;
        };
        let Ok(state) = self.state() else {
            return false;
        };
        if !state.supports_plugin_capability(name) {
            return false;
        }
        let Ok(Some(auth)) = state.db.lock().plugin_ui_snapshot(id.as_str()) else {
            return false;
        };
        auth.authority.permits_ui() && permits(&auth.grants, &capability)
    }

    fn platform_capabilities(&self) -> Vec<String> {
        let Ok(state) = self.state() else {
            return vec![];
        };
        let mut capabilities: Vec<_> = [
            "device:input",
            "file:transfer:selection",
            "file:private:export",
            "file:private:open",
            "file:private:reveal",
            "platform:control-pointer",
            "platform:read-clipboard",
            "platform:share-selection",
            "platform:paste-clipboard",
            ReviewAction::SimulateKeys.capability(),
            ReviewAction::ReadSelection.capability(),
            ReviewAction::WriteClipboard.capability(),
            ReviewAction::OpenUrl.capability(),
            ReviewAction::OpenApplication.capability(),
        ]
        .into_iter()
        .filter(|name| state.supports_plugin_capability(name))
        .map(str::to_owned)
        .collect();
        // A foreground clipboard bridge requires a local gesture. Background
        // receivers must use a ticketed adapter or request user confirmation.
        if state.mobile_input() {
            capabilities.push("platform:write-clipboard:foreground".into());
        }
        if state.approval.available(ReviewAction::OpenApplication)
            && state.events.can_list_applications()
        {
            state.approval.append_applications(&mut capabilities);
        }
        capabilities
    }

    fn log(&self, id: &PluginId, level: &str, text: &str, _: Option<&str>) -> Reply<()> {
        // Guest log text and context can contain private data. Keep metadata only.
        tracing::debug!(plugin = id.as_str(), level, bytes = text.len(), "guest log");
        Ok(())
    }

    fn devices(&self, id: &PluginId) -> Reply<Vec<DeviceTarget>> {
        let state = self.state()?;
        let targets = synra_core::plugin::device_targets(&state.db, Some(&state.kernel), id)?;
        #[cfg(any(test, feature = "test-peer"))]
        if let Some(sim) = &state.simulation {
            let mut targets = targets;
            let peer = sim.mobile_peer.lock().clone();
            for target in &mut targets {
                if peer.as_ref() == Some(&target.id) {
                    target.platform = synra_plugin_api::DevicePlatform::Android;
                }
            }
            return Ok(targets);
        }
        Ok(targets)
    }

    fn input_session(&self, id: &PluginId, request: &str) -> Reply<String> {
        super::views::input_request(&self.state()?, id, request)
    }

    fn device_plugin_status(
        &self,
        id: &PluginId,
        target: synra_protocol::DeviceId,
        capability: Option<&str>,
    ) -> Reply<synra_protocol::RequestId> {
        self.state()?.probe_status(id, target, capability)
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
    fn transfer_send(&self, plugin: &PluginId, handle: RequestId, limit: u32) -> Reply<TransferId> {
        self.state()?.send_attachment(plugin, handle, limit)
    }
    fn transfer_selection(&self, plugin: &PluginId, limit: u32) -> Reply<RequestId> {
        self.state()?.queue_selected_file(plugin, limit)
    }
    fn private_file(
        &self,
        plugin: &PluginId,
        call: synra_plugin_host::host_calls::FileCall,
    ) -> Reply<String> {
        self.state()?.private_file(plugin, call)
    }
    fn transfer_list(&self, plugin: &PluginId) -> Reply<String> {
        self.state()?.attachment_tasks(plugin)
    }
    fn transfer_status(&self, plugin: &PluginId, id: TransferId) -> Reply<String> {
        self.state()?.attachment_status(plugin, id)
    }
    fn transfer_cancel(&self, plugin: &PluginId, id: TransferId) -> Reply<()> {
        self.state()?.cancel_attachment(plugin, id)
    }
    fn platform(
        &self,
        id: &PluginId,
        action: PlatformAction,
        argument: &str,
    ) -> Reply<Option<String>> {
        if action == PlatformAction::ReadClipboard
            || (action == PlatformAction::WriteClipboard && self.state()?.mobile_input())
        {
            if !self.can(id, action.capability()) {
                return Err(CallError::new(
                    CallError::CAPABILITY_DENIED,
                    "clipboard denied",
                ));
            }
            return super::views::clipboard_access(
                &self.state()?,
                id,
                (action == PlatformAction::WriteClipboard).then_some(argument),
            );
        }
        let review = match action {
            PlatformAction::ReadSelection => Some(ReviewAction::ReadSelection),
            PlatformAction::WriteClipboard => Some(ReviewAction::WriteClipboard),
            PlatformAction::OpenUrl => Some(ReviewAction::OpenUrl),
            PlatformAction::OpenPath => Some(ReviewAction::OpenApplication),
            PlatformAction::SimulateKeys
                if self.state()?.approval.available(ReviewAction::SimulateKeys) =>
            {
                Some(ReviewAction::SimulateKeys)
            }
            _ => None,
        };
        if let Some(kind) = review {
            return self.state()?.request_approval(id, kind, argument).map(Some);
        }
        #[cfg(any(test, feature = "test-peer"))]
        if action == PlatformAction::SimulateKeys
            && self.can(id, "platform:simulate-keys")
            && let Some(sim) = &self.state()?.simulation
        {
            return sim.record(argument);
        }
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

#[cfg(test)]
mod locale_tests;
#[cfg(test)]
mod theme_tests;
