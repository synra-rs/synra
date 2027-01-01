//! Android UI adapter linked into the process owner's mobile library.
#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]
mod bridge;
mod pointer;

use std::sync::{Arc, OnceLock, Weak};
pub use synra_app_ui::handoff;
use synra_host::{Host, HostConfig};
static REQUESTS: OnceLock<(handoff::Sender, handoff::Receiver)> = OnceLock::new();

pub fn requests() -> handoff::Sender {
    REQUESTS.get_or_init(handoff::channel).0.clone()
}

pub use synra_app_ui::{ClipboardService, SystemDialogs, TouchService};
static DIALOGS: OnceLock<SystemDialogs> = OnceLock::new();
static TOUCH: OnceLock<TouchService> = OnceLock::new();
static CLIPBOARD: OnceLock<ClipboardService> = OnceLock::new();
static OWNER: OnceLock<(Weak<Host>, HostConfig)> = OnceLock::new();

/// A recreated Activity can reattach to the process owner, never swap its profile.
pub fn bind(
    owner: &Arc<Host>,
    directory: &std::path::Path,
    clipboard: ClipboardService,
    touch: TouchService,
    dialogs: SystemDialogs,
) -> bool {
    let (current, _) = OWNER.get_or_init(|| {
        (
            Arc::downgrade(owner),
            HostConfig {
                directory: directory.to_owned(),
                network: synra_host::Network::Lan,
                display_name: None,
            },
        )
    });
    if !current.ptr_eq(&Arc::downgrade(owner)) {
        return false;
    }
    DIALOGS.get_or_init(|| dialogs);
    TOUCH.get_or_init(|| touch);
    CLIPBOARD.get_or_init(|| clipboard);
    true
}
