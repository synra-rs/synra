//! Map manifest requests to capabilities that this native host can provide.
mod description;
use super::{PluginLibrary, State};
use crate::ReviewAction;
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
    ReadClipboard,
    ShareSelection,
    PasteClipboard,
    SendSelection,
    WriteClipboard,
    OpenUrl,
    OpenApplication,
    SimulateKeys,
    ReadSelection,
    LocalStorage,
    Devices,
    WatchDevices,
    Send,
    SendFile,
    ReceiveFile,
    ControlPointer,
    Input,
    ReadTransfer,
    CancelTransfer,
    ListFiles,
    ImportFile,
    ExportFile,
    OpenFile,
    RevealFile,
    RemoveFile,
    Emit,
    Subscribe,
    Log,
    Unavailable,
}

impl CapabilityKind {
    fn available(self, state: &State) -> bool {
        match self {
            Self::Unavailable => false,
            Self::Input | Self::ExportFile => state.mobile_input(),
            Self::RevealFile => !state.mobile_input(),
            Self::ControlPointer => state.pointer_receiver().is_some(),
            Self::OpenApplication => state.approval.available(ReviewAction::OpenApplication),
            Self::OpenUrl => state.approval.available(ReviewAction::OpenUrl),
            Self::ReadClipboard => state.mobile_input() || cfg!(windows),
            Self::PasteClipboard => {
                !state.mobile_input()
                    && state.approval.available(ReviewAction::SimulateKeys)
                    && state.approval.available(ReviewAction::WriteClipboard)
            }
            Self::SendSelection => !state.mobile_input() && state.can_select_file(),
            Self::ShareSelection => {
                !state.mobile_input() && state.approval.available(ReviewAction::ReadSelection)
            }
            Self::WriteClipboard => {
                state.mobile_input() || state.approval.available(ReviewAction::WriteClipboard)
            }
            Self::ReadSelection => state.approval.available(ReviewAction::ReadSelection),
            Self::SimulateKeys => {
                #[cfg(any(test, feature = "test-peer"))]
                if state.simulation.as_ref().is_some_and(|s| s.records_keys()) {
                    return true;
                }
                state.approval.available(ReviewAction::SimulateKeys)
            }
            _ => true,
        }
    }

    fn for_name(name: &str) -> Self {
        match name {
            "platform:read-clipboard" => Self::ReadClipboard,
            "platform:share-selection" => Self::ShareSelection,
            "platform:paste-clipboard" => Self::PasteClipboard,
            "file:transfer:selection" => Self::SendSelection,
            "platform:read-selection" => Self::ReadSelection,
            "platform:simulate-keys" => Self::SimulateKeys,
            "platform:open-path" => Self::OpenApplication,
            "platform:open-url" => Self::OpenUrl,
            "platform:write-clipboard" => Self::WriteClipboard,
            "file:transfer:send" => Self::SendFile,
            "file:transfer:receive" => Self::ReceiveFile,
            "platform:control-pointer" => Self::ControlPointer,
            "file:transfer:read" => Self::ReadTransfer,
            "file:transfer:cancel" => Self::CancelTransfer,
            "file:private:list" => Self::ListFiles,
            "file:private:import" => Self::ImportFile,
            "file:private:export" => Self::ExportFile,
            "file:private:open" => Self::OpenFile,
            "file:private:reveal" => Self::RevealFile,
            "file:private:remove" => Self::RemoveFile,
            "storage:local:read" => Self::ReadLocal,
            "storage:local:write" => Self::WriteLocal,
            "storage:local:*" => Self::LocalStorage,
            "device:input" => Self::Input,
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

impl State {
    pub(super) fn supports_plugin_capability(&self, name: &str) -> bool {
        CapabilityKind::for_name(name).available(self)
    }
}

impl PluginLibrary {
    /// Resolve both package previews and installed cards against the same
    /// adapters used for consent and host calls, before publishing the snapshot.
    pub(super) fn project_capabilities(&mut self, state: &State) {
        let installed = std::sync::Arc::make_mut(&mut self.installed)
            .iter_mut()
            .flat_map(|p| &mut p.capabilities);
        let review = self.review.iter_mut().flat_map(|p| &mut p.capabilities);
        for cap in installed.chain(review) {
            if !cap.kind.available(state) {
                cap.kind = CapabilityKind::Unavailable;
            }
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
