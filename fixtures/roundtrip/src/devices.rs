//! Observe the generated WIT fields as an independent plugin would.
use serde_json::json;
use synra_plugin_sdk::{DeviceKind, DevicePlatform, Outcome, host};

pub(super) fn targets() -> Outcome {
    let devices = match host::device_list() {
        Ok(devices) => devices,
        // Demonstrate that a guest can handle a read failure without trapping.
        Err(error) => return Outcome::Ok(json!({"error": error.code}).to_string()),
    };
    let mut peers = json!({});
    for device in devices {
        let kind = match device.kind {
            DeviceKind::Mobile => "mobile",
            DeviceKind::Desktop => "desktop",
            DeviceKind::Headless => "headless",
        };
        let platform = match device.platform {
            DevicePlatform::Desktop => "desktop",
            DevicePlatform::Windows => "windows",
            DevicePlatform::Macos => "macos",
            DevicePlatform::Linux => "linux",
            DevicePlatform::Mobile => "mobile",
            DevicePlatform::Android => "android",
            DevicePlatform::Ios => "ios",
            DevicePlatform::Headless => "headless",
        };
        peers[device.id] = json!({
            "name": device.name, "kind": kind, "platform": platform, "online": device.online
        });
    }
    Outcome::Ok(peers.to_string())
}
