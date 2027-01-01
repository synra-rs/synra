//! Optional Android UI adapter linked into the process owner's mobile library.
#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]
mod bridge;

use std::sync::{Arc, OnceLock, Weak};
use synra_host::{Host, HostConfig};

static OWNER: OnceLock<(Weak<Host>, HostConfig)> = OnceLock::new();

/// A recreated Activity can reattach to the process owner, never swap its profile.
pub fn bind(owner: &Arc<Host>, directory: &std::path::Path) -> bool {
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
    current.ptr_eq(&Arc::downgrade(owner))
}
