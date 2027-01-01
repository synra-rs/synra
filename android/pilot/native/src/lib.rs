//! Android pilot only. The production mobile library remains independent.
#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]
mod bridge;
