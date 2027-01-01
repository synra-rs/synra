//! Foreground-only input. The client cannot provide an address, session or command.
use super::{MobileError, Panel};
use std::sync::Arc;
use synra_host::{
    GestureConnection, GestureOffer, GesturePad, PointerPhase,
    surface::{Change, Contact, Geometry},
};

#[derive(uniffi::Object)]
pub struct TouchOffer {
    name: String,
    target: String,
    proposal: GestureOffer,
}

#[uniffi::export]
impl Panel {
    pub fn touch_offer(&self, token: String, node: u32) -> Result<Arc<TouchOffer>, MobileError> {
        let current = self.current.lock();
        let live = current
            .as_ref()
            .filter(|p| {
                !token.is_empty() && p.token == token && p.sync.is_none() && p.file.is_none()
            })
            .ok_or(MobileError::Stale)?;
        let proposal = live
            .page
            .gesture_offer(node)
            .map_err(|_| MobileError::Unavailable)?;
        Ok(TouchOffer::new(proposal))
    }
}

impl TouchOffer {
    pub(crate) fn new(proposal: GestureOffer) -> Arc<Self> {
        let name = proposal.name().chars()
            .filter(|c| !c.is_control() && !matches!(c,
                '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
            .take(64).collect();
        Arc::new(TouchOffer {
            name,
            target: proposal.target().to_string(),
            proposal,
        })
    }
}

#[uniffi::export]
impl TouchOffer {
    pub fn name(&self) -> String {
        self.name.clone()
    }

    pub fn target(&self) -> String {
        self.target.clone()
    }

    /// Called on loss of foreground even before connect returns to the UI.
    pub fn cancel(&self) {
        self.proposal.cancel();
    }

    pub fn connect(&self) -> Result<Arc<TouchConnection>, MobileError> {
        let link = self
            .proposal
            .connect()
            .map_err(|_| MobileError::Unavailable)?;
        Ok(Arc::new(TouchConnection { link }))
    }
}

#[derive(uniffi::Enum, PartialEq, Debug)]
pub enum TouchPhase {
    Pending,
    Active,
    Ended,
}

#[derive(uniffi::Object)]
pub struct TouchConnection {
    link: GestureConnection,
}

#[uniffi::export]
impl TouchConnection {
    pub fn renew(&self) -> TouchPhase {
        match self.link.renew() {
            PointerPhase::Pending | PointerPhase::Allowed => TouchPhase::Pending,
            PointerPhase::Active => TouchPhase::Active,
            PointerPhase::Ended => TouchPhase::Ended,
        }
    }

    pub fn capture(&self, bounds: TouchBounds) -> Result<Arc<TouchPad>, MobileError> {
        let pad = self
            .link
            .capture(bounds.into())
            .map_err(|_| MobileError::Unavailable)?;
        Ok(Arc::new(TouchPad { pad }))
    }

    pub fn begin_timing(&self, platform_us: u64) -> bool {
        self.link.begin_timing(platform_us)
    }

    pub fn timing_report(&self) -> Option<String> {
        self.link.timing_report()
    }

    pub fn stop(&self) {
        self.link.stop();
    }
}

#[derive(uniffi::Record)]
pub struct TouchBounds {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl From<TouchBounds> for Geometry {
    fn from(value: TouchBounds) -> Self {
        Self {
            width: value.width,
            height: value.height,
            scale: value.scale,
        }
    }
}

#[derive(uniffi::Enum)]
pub enum TouchChange {
    Down { id: u32 },
    Move,
    Up { id: u32 },
}

#[derive(uniffi::Record)]
pub struct TouchPoint {
    pub id: u32,
    pub x: f64,
    pub y: f64,
}

impl From<TouchPoint> for Contact {
    fn from(p: TouchPoint) -> Self {
        Self {
            id: p.id,
            x: p.x,
            y: p.y,
        }
    }
}

#[derive(uniffi::Object)]
pub struct TouchPad {
    pad: GesturePad,
}

#[uniffi::export]
impl TouchPad {
    /// At most two contacts. Never build an event list on the UI thread.
    pub fn input(
        &self,
        time_us: u64,
        bounds: TouchBounds,
        change: TouchChange,
        first: TouchPoint,
        second: Option<TouchPoint>,
    ) -> Result<bool, MobileError> {
        let change = match change {
            TouchChange::Down { id } => Change::Down(id),
            TouchChange::Move => Change::Move,
            TouchChange::Up { id } => Change::Up(id),
        };
        let first = first.into();
        let points: &[Contact] = match second {
            Some(p) => &[first, p.into()],
            None => &[first],
        };
        self.pad
            .input(time_us, bounds.into(), change, points)
            .map_err(|_| MobileError::Stale)?;
        Ok(self.pad.needs_frame())
    }

    pub fn tick(&self, now_us: u64) -> Result<bool, MobileError> {
        self.pad.tick(now_us).map_err(|_| MobileError::Stale)?;
        Ok(self.pad.needs_frame())
    }

    /// The only consumer. Returns a one-shot deadline in the caller's clock.
    pub async fn dispatch(&self) -> Result<Option<u64>, MobileError> {
        self.pad.dispatch().await.map_err(|_| MobileError::Stale)?;
        Ok(self.pad.deadline())
    }

    pub fn cancel(&self) {
        self.pad.cancel();
    }
}
