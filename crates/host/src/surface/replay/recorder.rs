//! Isolated recorder, optionally forwarding frames to an already approved
//! loopback test connection. No access to native pointer APIs.
use parking_lot::Mutex;
use serde_json::{Value, json};
use synra_plugin_host::host_calls::{CallError, Host, PlatformAction};
use synra_protocol::PluginId;

type Reply<T> = Result<T, CallError>;

#[derive(Default)]
pub(super) struct Recorder {
    pub probe: std::sync::OnceLock<std::sync::Arc<crate::PointerProbe>>,
    pub commands: Mutex<Vec<Value>>,
    open: Mutex<bool>,
}

impl Recorder {
    pub fn closed(&self) -> bool {
        !*self.open.lock()
    }
}

impl Host for Recorder {
    fn input_session(&self, plugin: &PluginId, request: &str) -> Reply<String> {
        assert_eq!(plugin.as_str(), "@synra-plugin/touchpad");
        let msg: Value = serde_json::from_str(request).unwrap();
        let mut open = self.open.lock();
        if msg["op"] == "open" {
            assert!(!*open);
            assert_eq!(msg["target"], super::TARGET);
            *open = true;
        } else {
            assert!(*open);
            assert_eq!(msg["session"], "test-session");
            match msg["op"].as_str() {
                Some("frame") => {
                    if let Some(probe) = self.probe.get() {
                        let commands: Vec<synra_core::input::Command> =
                            serde_json::from_value(msg["commands"].clone()).unwrap();
                        let response = probe
                            .frame(&commands)
                            .map_err(|e| CallError::new("frameFailed", e.to_string()))?;
                        assert_eq!(response["phase"], "active");
                    }
                    self.commands
                        .lock()
                        .extend(msg["commands"].as_array().unwrap().iter().cloned());
                }
                Some("status") => {}
                Some("close") => *open = false,
                _ => return Err(CallError::unknown("input operation")),
            }
        }
        Ok(
            json!({"session":"test-session","target":super::TARGET,"phase":if *open {"active"} else {"ended"}})
                .to_string(),
        )
    }

    fn action_declare(&self, _: &PluginId, name: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown(name))
    }
    fn can(&self, _: &PluginId, cap: &str) -> bool {
        matches!(cap, "device:input" | "device:list") || cap.starts_with("device:send:")
    }
    fn host_kind(&self) -> String {
        "mobile".into()
    }
    fn sdk_version(&self) -> String {
        synra_plugin_host::SDK_VERSION.into()
    }
    fn locale(&self) -> String {
        "zh-CN".into()
    }
    fn dark_mode(&self) -> bool {
        true
    }
    fn platform_capabilities(&self) -> Vec<String> {
        vec!["device:input".into()]
    }
    fn log(&self, _: &PluginId, _: &str, _: &str, _: Option<&str>) -> Reply<()> {
        Err(CallError::unknown("log"))
    }
    fn event_emit(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown("event-emit"))
    }
    fn devices(&self, _: &PluginId) -> Reply<Vec<synra_plugin_api::DeviceTarget>> {
        Ok(vec![synra_plugin_api::DeviceTarget::new(
            super::TARGET.into(),
            "Desktop".into(),
            synra_plugin_api::DevicePlatform::Windows,
            true,
        )])
    }
    fn device_send(&self, _: &PluginId, _: &str, _: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown("device-send"))
    }
    fn device_broadcast(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown("device-broadcast"))
    }
    fn storage_get(&self, _: &PluginId, _: &str) -> Reply<Option<String>> {
        Err(CallError::unknown("storage-get"))
    }
    fn storage_set(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown("storage-set"))
    }
    fn storage_delete(&self, _: &PluginId, _: &str) -> Reply<()> {
        Err(CallError::unknown("storage-delete"))
    }
    fn storage_keys(&self, _: &PluginId, _: Option<&str>) -> Reply<Vec<String>> {
        Err(CallError::unknown("storage-keys"))
    }
    fn storage_used(&self, _: &PluginId) -> Reply<u64> {
        Err(CallError::unknown("storage-used"))
    }
    fn secret_get(&self, _: &PluginId, _: &str) -> Reply<Option<String>> {
        Err(CallError::unknown("secret-get"))
    }
    fn secret_set(&self, _: &PluginId, _: &str, _: &str) -> Reply<()> {
        Err(CallError::unknown("secret-set"))
    }
    fn secret_delete(&self, _: &PluginId, _: &str) -> Reply<()> {
        Err(CallError::unknown("secret-delete"))
    }
    fn fetch(&self, _: &PluginId, _: &str) -> Reply<String> {
        Err(CallError::unknown("fetch"))
    }
    fn platform(&self, _: &PluginId, _: PlatformAction, _: &str) -> Reply<Option<String>> {
        Err(CallError::unknown("platform"))
    }
    fn action_list(&self, _: &PluginId) -> Reply<String> {
        Err(CallError::unknown("action-list"))
    }
    fn action_invoke(&self, _: &PluginId, _: &str, _: &str, _: &str) -> Reply<String> {
        Err(CallError::unknown("action-invoke"))
    }
}
