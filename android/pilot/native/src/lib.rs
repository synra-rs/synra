//! Optional Android UI adapter linked into the process owner's mobile library.
#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]
mod bridge;

use std::sync::{Arc, OnceLock, Weak};
use synra_host::{Host, HostConfig};

pub use synra_app_ui::ClipboardService;
static CLIPBOARD: OnceLock<ClipboardService> = OnceLock::new();
static OWNER: OnceLock<(Weak<Host>, HostConfig)> = OnceLock::new();

/// A recreated Activity can reattach to the process owner, never swap its profile.
pub fn bind(owner: &Arc<Host>, directory: &std::path::Path, clipboard: ClipboardService) -> bool {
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
    CLIPBOARD.get_or_init(|| clipboard);
    true
}
