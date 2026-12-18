//! Map manifest requests to capabilities that this native host can provide.
use synra_plugin_api::Manifest;

#[derive(Debug, Clone)]
pub struct Capability {
    pub name: String,
    pub optional: bool,
    pub kind: CapabilityKind,
    pub reason: Option<String>,
    pub granted: bool,
}

/// The native handler set, independent of the guest's declared capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityKind {
    ReadLocal,
    WriteLocal,
    WriteClipboard,
    OpenUrl,
    OpenApplication,
    LocalStorage,
    Devices,
    WatchDevices,
    Send,
    SendFile,
    ControlPointer,
    Input,
    ReadTransfer,
    Emit,
    Subscribe,
    Log,
    Unavailable,
}

impl CapabilityKind {
    pub(super) fn for_name(name: &str) -> Self {
        match name {
            "platform:open-path" if cfg!(windows) => Self::OpenApplication,
            "platform:open-url" if cfg!(windows) => Self::OpenUrl,
            "platform:write-clipboard" if cfg!(windows) => Self::WriteClipboard,
            "file:transfer:send" => Self::SendFile,
            "platform:control-pointer" if synra_platform::pointer::supported() => {
                Self::ControlPointer
            }
            "file:transfer:read" => Self::ReadTransfer,
            "storage:local:read" => Self::ReadLocal,
            "storage:local:write" => Self::WriteLocal,
            "storage:local:*" => Self::LocalStorage,
            "device:input" if cfg!(target_os = "android") => Self::Input,
            "device:list" => Self::Devices,
            "event:subscribe:_synra.device.changed" => Self::WatchDevices,
            name if name.starts_with("device:send:") => Self::Send,
            name if name.starts_with("event:emit:_plugin.") => Self::Emit,
            name if name.starts_with("event:subscribe:_plugin.") => Self::Subscribe,
            name if name.starts_with("log:") => Self::Log,
            _ => Self::Unavailable,
        }
    }
}

pub(super) fn requested(manifest: &Manifest) -> Vec<Capability> {
    manifest
        .capabilities
        .iter()
        .map(|cap| Capability {
            name: cap.cap.clone(),
            optional: cap.optional,
            kind: CapabilityKind::for_name(&cap.cap),
            reason: cap.reason.clone(),
            granted: false,
        })
        .collect()
}
