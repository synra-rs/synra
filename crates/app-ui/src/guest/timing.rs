//! One smoke-only timeline per reservation. Never hold a window, plugin,
//! publication, or user input while measuring a hidden test window.
use anyhow::{Context, Result, ensure};
use gpui::{Div, canvas, prelude::*, px};
use std::{cell::OnceCell, rc::Rc, time::Instant};

pub(crate) struct Timeline {
    reserved: Instant,
    verified: OnceCell<Instant>,
    created: OnceCell<Instant>,
    painted: OnceCell<Instant>,
    first_button: OnceCell<(Instant, Instant)>,
}

impl Timeline {
    pub(crate) fn start() -> Rc<Self> {
        Rc::new(Self {
            reserved: Instant::now(),
            verified: OnceCell::new(),
            created: OnceCell::new(),
            painted: OnceCell::new(),
            first_button: OnceCell::new(),
        })
    }

    pub(crate) fn verified(&self) {
        self.verified.get_or_init(Instant::now);
    }

    pub(crate) fn created(&self) {
        self.created.get_or_init(Instant::now);
    }

    /// Measure GPUI paint, not display presentation or a simulated frame callback.
    pub(crate) fn observe(self: &Rc<Self>, content: Div) -> Div {
        if self.painted.get().is_some() {
            return content;
        }
        let times = self.clone();
        content.child(
            canvas(
                |_, _, _| {},
                move |bounds, (), _, _| {
                    if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
                        times.painted.get_or_init(Instant::now);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    pub(crate) fn button_reply(&self, start: Instant) {
        self.first_button.get_or_init(|| (start, Instant::now()));
    }

    /// Called only after the smoke driver has checked the resulting page state.
    pub(crate) fn report(&self, scenario: &'static str) -> Result<()> {
        let verified = *self.verified.get().context("no verified plugin page")?;
        let created = *self.created.get().context("no plugin window")?;
        let paint = *self.painted.get().context("no valid plugin paint")?;
        let (action, reply) = *self.first_button.get().context("no plugin button reply")?;
        ensure!(
            [self.reserved, verified, created, paint, action, reply].is_sorted(),
            "plugin window timing out of sequence"
        );
        println!(
            "GPUI guest {scenario} (hidden, us): verified={} created={} paint={} button_reply={}",
            (verified - self.reserved).as_micros(),
            (created - self.reserved).as_micros(),
            (paint - self.reserved).as_micros(),
            (reply - action).as_micros(),
        );
        Ok(())
    }
}
