//! Headless application services. This crate cannot depend on the desktop UI.
mod devices;
pub mod directory;
mod live;
mod outgoing;
mod plugin_state;
mod presentation;
mod requests;
pub use outgoing::SendIssue;
pub use plugin_state::{PluginControls, PluginStatus};
pub use presentation::ViewRole;
pub mod rules;
mod session;
pub mod surface;

pub use devices::Catalog;
pub use live::PointerAction;
pub use live::diagnostics;
#[cfg(any(test, feature = "test-peer"))]
pub use live::fixture::{
    navigation_fixture, plugin_fixture, published_fixture, signed_fixture, storage_fixture,
    view_fixture,
};
pub use live::plugins::{ActionIcon, ActivityBookmark, InstalledInactive, Navigation, Shortcut};
pub use live::plugins::{
    AuditOutcome, AuditRow, Capability, KeyDecision, MAX_AUDIT_DAYS, PackageReview, PluginAction,
    PluginActivity, PluginCard, PluginKey, PluginLibrary, SendDecision, SendReport, SigningKey,
    UpdatePolicy, UpdateSources, UpdateStatus,
};
pub use live::plugins::{CapabilityKind, GestureConnection, GestureOffer, GesturePad};
#[cfg(feature = "registry")]
pub use live::plugins::{Discovery, DownloadTicket, Listing};
pub use live::plugins::{
    FileAction, FileChoice, FileDialog, FileRequest, PageChanges, PageUpdate, PluginPage,
};
pub use live::{ActionPrompt, ActionReview, AppName, ApprovedFile, ImportHandle, MAX_APPLICATIONS};
pub use live::{
    DeviceChange, Host, HostConfig, InstallReview, Language, Locale, Network, PairingAction,
    PluginSyncPlan, Profile, Recovery, Snapshot, StartupPreferences, Subscription, SyncFailure,
    Theme, Transfer, TransferAction, TransferState,
};
#[cfg(any(test, feature = "test-peer"))]
pub use live::{PointerEvent, PointerProbe};
pub use session::{Activation, PublicationError, ReadTicket, ViewSession};
pub use synra_core::input::{Phase as PointerPhase, Snapshot as PointerSession};
pub use synra_core::pairing::Pending as Pairing;
pub use synra_core::plugin_events::ReviewAction;
pub use synra_ipc::DeviceCard;
pub use synra_plugin_ui::view;
pub use synra_protocol::DeviceId;
pub use synra_protocol::RequestId;
pub use synra_protocol::ids::SessionId;
pub use synra_registry::{ConfigError as SourceError, ConfigReason as SourceIssue};
