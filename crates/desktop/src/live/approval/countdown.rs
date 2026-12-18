//! The timer invalidates only the badge. A hidden badge does not rearm itself.
use gpui::{Context, Render, Task, Window, prelude::*};
use std::time::{Duration, Instant};
use synra_ui::{Tone, palette::current};

pub(crate) struct Countdown {
    expires: Instant,
    tick: Option<Task<()>>,
}

impl Countdown {
    pub(super) fn new(expires: Instant) -> Self {
        Self {
            expires,
            tick: None,
        }
    }
}

impl Render for Countdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = self.expires.saturating_duration_since(Instant::now());
        let seconds = left.as_secs() + u64::from(left.subsec_nanos() != 0);
        if seconds > 0 && self.tick.is_none() {
            let delay = left - Duration::from_secs(seconds - 1);
            let timer = cx.background_executor().timer(delay);
            self.tick = Some(cx.spawn(async move |weak, cx| {
                timer.await;
                let _ = weak.update(cx, |badge, cx| {
                    badge.tick = None;
                    cx.notify();
                });
            }));
        }
        let lang = crate::language::language(cx);
        let label = if seconds == 0 {
            lang.text("已过期", "Expired").to_owned()
        } else {
            crate::localized!(lang, "剩余 {seconds} 秒", "{seconds}s left")
        };
        current(cx).status(
            label,
            if seconds <= 5 {
                Tone::Warning
            } else {
                Tone::Neutral
            },
        )
    }
}
