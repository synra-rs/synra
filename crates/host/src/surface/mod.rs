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

/// Surface-relative position. Physical pixels on input, logical units on output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub id: u32,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Down(u32),
    Move,
    /// The platform snapshot still includes the lifting contact.
    Up(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Down,
    Move,
    FinalPosition,
    Up,
    Hold,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// IDs include moves superseded before the next display frame.
    pub first_id: u64,
    pub id: u64,
    pub time_us: u64,
    pub kind: Kind,
    pub contacts: Vec<Contact>,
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

pub const MAX_CONTACTS: usize = 2;
pub const MAX_BATCH: usize = 8;
pub const CAPACITY: usize = 32;
