//! Opt-in, session-local observations. No gesture positions, identities or commands.
//! Never lock, allocate or read the timing clock on the platform input thread.
use super::GestureConnection;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::time::Instant;
use synra_plugin_api::gestures::Sample;

#[cfg(test)]
mod tests;

// Keep a fixed prefix so late replies cannot alias a newer sample.
const LIMIT: usize = 1024;

pub(super) struct Timing {
    platform_us: u64,
    origin: Instant,
    window: Mutex<Window>,
}

impl GestureConnection {
    /// Anchor the platform's event clock immediately before the first capture.
    pub fn begin_timing(&self, platform_us: u64) -> bool {
        let timing = Timing {
            platform_us,
            origin: Instant::now(),
            window: Mutex::new(Window::default()),
        };
        self.control.capture.get().is_none() && self.control.timing.set(timing).is_ok()
    }

    /// Take a summary after stopping. Does not renew, send or wait for another ACK.
    pub fn timing_report(&self) -> Option<String> {
        let timing = self.control.timing.get()?;
        Some(timing.window.lock().report().to_string())
    }
}

impl Timing {
    pub(super) fn now(&self) -> u64 {
        self.origin.elapsed().as_micros() as u64
    }

    pub(super) fn received(&self, samples: &[Sample]) {
        let now = self.now();
        let mut window = self.window.lock();
        for sample in samples {
            let Some(at) = sample.time_us.checked_sub(self.platform_us) else {
                window.unmatched += 1;
                continue;
            };
            window.add(sample.first_id, sample.id, at, now);
        }
    }

    pub(super) fn guest(&self, start: u64) {
        let elapsed = self.now().saturating_sub(start);
        let mut w = self.window.lock();
        if w.guest_us.len() < LIMIT {
            w.guest_us.push(elapsed);
        }
    }

    pub(super) fn request(&self, body: &Value) -> u64 {
        let start = self.now();
        if let Some(id) = body["sampleId"].as_u64() {
            self.window.lock().frame(id, start);
        }
        start
    }

    pub(super) fn reply(&self, start: u64, reply: &Value) {
        let end = self.now();
        if let Some(receipts) = reply["receipts"].as_array() {
            let mut w = self.window.lock();
            for receipt in receipts {
                w.ack(start, end, receipt);
            }
        }
    }
}

struct Entry {
    id: u64,
    at: u64,
    age: u64,
    frame: Option<u64>,
    acknowledged: bool,
}

#[derive(Default)]
struct Window {
    entries: Vec<Entry>,
    guest_us: Vec<u64>,
    ack_us: Vec<u64>,
    oldest_us: Vec<u64>,
    merged_samples: u64,
    merged_frames: usize,
    unmatched: usize,
    max_bracket_us: u64,
    truncated: bool,
}

impl Window {
    fn add(&mut self, first: u64, id: u64, at: u64, received: u64) {
        if self.entries.len() >= LIMIT {
            self.truncated = true;
            return;
        }
        self.merged_samples += id.saturating_sub(first);
        self.entries.push(Entry {
            id,
            at,
            age: received.saturating_sub(at),
            frame: None,
            acknowledged: false,
        });
    }

    fn frame(&mut self, id: u64, at: u64) {
        if self.truncated {
            return;
        }
        match self.entries.iter_mut().rev().find(|e| e.id == id) {
            Some(e) if e.frame.is_none() => e.frame = Some(at),
            _ => self.unmatched += 1,
        }
    }

    fn index(&self, id: &Value) -> Option<usize> {
        let id = id.as_u64()?;
        self.entries.binary_search_by_key(&id, |e| e.id).ok()
    }

    fn ack(&mut self, start: u64, end: u64, receipt: &Value) {
        let (Some(first), Some(last), Some(age)) = (
            self.index(&receipt["first"]),
            self.index(&receipt["last"]),
            receipt["ageUs"].as_u64(),
        ) else {
            if !self.truncated {
                self.unmatched += 1;
            }
            return;
        };
        if first > last || age > end {
            self.unmatched += 1;
            return;
        }
        let group = &mut self.entries[first..=last];
        if group[0].frame.is_none()
            || group[group.len() - 1].frame.is_none()
            || group.iter().any(|e| e.acknowledged)
        {
            self.unmatched += 1;
            return;
        }
        // Core measures age when serializing. Bound the estimate by the full
        // call interval rather than including the wait for the next status poll.
        let width = end - start;
        let at = (start + width / 2).saturating_sub(age);
        self.max_bracket_us = self.max_bracket_us.max(width);
        self.oldest_us.push(at.saturating_sub(group[0].at));
        self.ack_us
            .push(at.saturating_sub(group[group.len() - 1].at));
        let mut frames = 0;
        for entry in group.iter_mut().filter(|e| e.frame.is_some()) {
            entry.acknowledged = true;
            frames += 1;
        }
        self.merged_frames += frames - 1;
    }

    fn report(&self) -> Value {
        let entries = &self.entries;
        let frames = entries.iter().filter(|e| e.frame.is_some()).count();
        let span = entries
            .first()
            .zip(entries.last())
            .map_or(0, |(first, last)| last.at.saturating_sub(first.at));
        json!({
            "samples": entries.len(), "mergedSamples": self.merged_samples, "spanUs": span,
            "frames": frames, "mergedFrames": self.merged_frames, "acks": self.ack_us.len(),
            "unackedFrames": entries.iter().filter(|e| e.frame.is_some() && !e.acknowledged).count(),
            "unmatched": self.unmatched, "truncated": self.truncated,
            "bracketMaxUs": self.max_bracket_us,
            "dispatchUs": distribution(entries.iter().map(|e| e.age)),
            "guestCallUs": distribution(self.guest_us.iter().copied()),
            "frameUs": distribution(entries.iter().filter_map(|e| Some(e.frame?.saturating_sub(e.at)))),
            "ackUs": distribution(self.ack_us.iter().copied()),
            "oldestAckUs": distribution(self.oldest_us.iter().copied()),
        })
    }
}

// Nearest rank, including the maximum for small sample counts. Empty sets
// have no percentile, which is different from a measured zero.
fn distribution(values: impl Iterator<Item = u64>) -> Value {
    let mut sorted: Vec<_> = values.collect();
    if sorted.is_empty() {
        return Value::Null;
    }
    sorted.sort_unstable();
    let rank = |p: usize| sorted[(sorted.len() * p).div_ceil(100) - 1];
    json!({"n":sorted.len(),"p50":rank(50),"p95":rank(95),"p99":rank(99),"max":rank(100)})
}
