//! Optional Android UI adapter linked into the process owner's mobile library.
#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]
mod bridge;

use std::sync::{Arc, OnceLock, Weak};
use synra_host::Host;

static OWNER: OnceLock<Weak<Host>> = OnceLock::new();

/// A recreated Activity can reattach to the process owner, never swap its profile.
pub fn bind(owner: &Arc<Host>) -> bool {
    OWNER
        .get_or_init(|| Arc::downgrade(owner))
        .ptr_eq(&Arc::downgrade(owner))
}
