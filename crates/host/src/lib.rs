//! Headless application services. This crate cannot depend on the desktop UI.
mod devices;
mod live;
mod session;

pub use devices::Catalog;
pub use live::{
    Host, HostConfig, Network, PairingAction, Profile, Snapshot, Subscription, Transfer,
    TransferAction, TransferState,
};
pub use session::{Activation, ViewSession};
pub use synra_core::pairing::Pending as Pairing;
pub use synra_ipc::DeviceCard;
pub use synra_protocol::DeviceId;
pub use synra_protocol::RequestId;
