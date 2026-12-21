//! The kernel updates routing on every packet. Persist unchanged metadata
//! less often and flush the latest timestamp on departure or clean shutdown.
use super::Seen;
use std::collections::HashMap;

const FLUSH_MS: i64 = 15_000;
const LIMIT: usize = 512;

#[derive(Default)]
pub(super) struct Sightings(HashMap<String, Entry>);

struct Entry {
    latest: Seen,
    stored: i64,
}

impl Sightings {
    pub(super) fn observe(&mut self, mut row: Seen, online: bool) -> Option<Seen> {
        if !online {
            // Goodbye can synthetically age the timestamp to expire a route.
            if let Some(entry) = self.0.remove(&row.device_id) {
                row.seen_at_ms = row.seen_at_ms.max(entry.latest.seen_at_ms);
            }
            return Some(row);
        }
        if let Some(entry) = self.0.get_mut(&row.device_id) {
            let elapsed = row.seen_at_ms.saturating_sub(entry.stored);
            if (0..FLUSH_MS).contains(&elapsed)
                && row.display_name == entry.latest.display_name
                && row.platform == entry.latest.platform
                && row.source == entry.latest.source
            {
                entry.latest.seen_at_ms = entry.latest.seen_at_ms.max(row.seen_at_ms);
                return None;
            }
        } else if self.0.len() >= LIMIT {
            return Some(row);
        }
        self.0.insert(
            row.device_id.clone(),
            Entry {
                stored: row.seen_at_ms,
                latest: row.clone(),
            },
        );
        Some(row)
    }

    pub(super) fn retry(&mut self, row: &Seen) {
        self.0.remove(&row.device_id);
    }

    pub(super) fn pending(self) -> impl Iterator<Item = Seen> {
        self.0
            .into_values()
            .filter_map(|entry| (entry.latest.seen_at_ms > entry.stored).then_some(entry.latest))
    }
}

#[test]
fn coalesces_only_unchanged_online_sightings() {
    let mut cache = Sightings::default();
    let mut row = Seen {
        device_id: "one".into(),
        display_name: "Office".into(),
        platform: "desktop".into(),
        source: "localhost".into(),
        seen_at_ms: 1,
    };
    assert!(cache.observe(row.clone(), true).is_some());
    row.seen_at_ms += 1;
    assert!(cache.observe(row.clone(), true).is_none());
    row.source = "changed".into();
    assert!(cache.observe(row.clone(), true).is_some());
    cache.retry(&row);
    assert!(cache.observe(row.clone(), true).is_some());
    row.seen_at_ms += FLUSH_MS;
    assert!(cache.observe(row.clone(), true).is_some());
    row.seen_at_ms += 10;
    assert!(cache.observe(row.clone(), true).is_none());
    let mut offline = row.clone();
    offline.seen_at_ms = 0;
    assert_eq!(cache.observe(offline, false), Some(row.clone()));
    assert!(cache.observe(row.clone(), true).is_some());
    row.seen_at_ms += 1;
    assert!(cache.observe(row.clone(), true).is_none());
    assert_eq!(cache.pending().next(), Some(row));
}
