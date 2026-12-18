//! One native capture area per active foreground session. The host handles contact
//! lifetimes and sampling. Only the guest interprets positions as gestures.
mod capture;
mod pipe;

#[cfg(test)]
pub(crate) mod replay;
#[cfg(test)]
mod tests;

pub use capture::Capture;
pub use pipe::{Batch, Reader, Stop};

/// Physical bounds and pixels per logical unit at the start of capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl Geometry {
    fn valid(self) -> bool {
        self.width > 0
            && self.height > 0
            && self.scale.is_finite()
            && self.scale > 0.0
            && f64::from(self.width.max(self.height)) / self.scale <= 100_000.0
    }
}

pub use synra_plugin_api::gestures::{Contact, Contacts, Kind, MAX_BATCH, MAX_CONTACTS, Sample};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Down(u32),
    Move,
    /// The platform snapshot still includes the lifting contact.
    Up(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Cancelled,
    GeometryChanged,
    InvalidContacts,
    ClockReversed,
    Overflow,
    GuestFailed,
    Closed,
}

pub const CAPACITY: usize = 32;
