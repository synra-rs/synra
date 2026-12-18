use std::collections::VecDeque;
use synra_host::diagnostics::{CAPACITY, Entry, Level};

#[derive(Default)]
pub(super) struct Rows {
    pub language: synra_host::Language,
    retained: VecDeque<Entry>,
    pub visible: VecDeque<Entry>,
    pub query: String,
    pub level: Option<Level>,
}

pub(super) struct Delta {
    pub removed: usize,
    pub added: usize,
}

impl Rows {
    pub fn new(language: synra_host::Language) -> Self {
        Self {
            language,
            ..Default::default()
        }
    }

    pub fn cursor(&self) -> u64 {
        self.retained.back().map_or(0, |entry| entry.id)
    }

    pub fn dropped(&self) -> u64 {
        self.cursor().saturating_sub(CAPACITY as u64)
    }

    fn matches(&self, entry: &Entry) -> bool {
        let description = entry.event.describe_in(self.language);
        // The event catalog is static. Match ASCII labels without allocating
        // lowercased copies for every row, preserving exact non-ASCII bytes.
        let query = self.query.as_bytes();
        let contains = |text: &str| {
            text.as_bytes()
                .windows(query.len())
                .any(|part| part.eq_ignore_ascii_case(query))
        };
        self.level.is_none_or(|level| level == description.level)
            && (self.query.is_empty()
                || contains(description.message)
                || contains(description.detail))
    }

    pub fn filter(&mut self, level: Option<Level>) {
        self.level = level;
        self.visible = self
            .retained
            .iter()
            .filter(|entry| self.matches(entry))
            .copied()
            .collect();
    }

    // Journal batches always end at the newest event. A resumed view may
    // have missed several full rotations of the producer's ring.
    pub fn append(&mut self, entries: Vec<Entry>) -> Delta {
        let dropped = entries.last().unwrap().id.saturating_sub(CAPACITY as u64);
        let removed = self.visible.partition_point(|entry| entry.id <= dropped);
        self.visible.drain(..removed);
        let expired = self.retained.partition_point(|entry| entry.id <= dropped);
        self.retained.drain(..expired);
        let before = self.visible.len();
        for entry in entries {
            if self.matches(&entry) {
                self.visible.push_back(entry);
            }
            self.retained.push_back(entry);
        }
        Delta {
            removed,
            added: self.visible.len() - before,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synra_host::diagnostics::Event;

    fn batch(start: u64) -> Vec<Entry> {
        (start..start + CAPACITY as u64)
            .map(|id| Entry {
                id,
                elapsed_ms: id,
                event: if id % 2 == 0 {
                    Event::Scan
                } else {
                    Event::Listener
                },
            })
            .collect()
    }

    #[test]
    fn filter_and_resume_after_missing_multiple_rotations() {
        let mut rows = Rows::default();
        rows.append(batch(1));
        rows.query = "权限".into();
        rows.filter(Some(Level::Error));
        assert_eq!(rows.visible.len(), CAPACITY / 2);
        let delta = rows.append(batch(4097));
        assert_eq!((delta.removed, delta.added), (CAPACITY / 2, CAPACITY / 2));
        assert_eq!(rows.dropped(), 4096);
        assert_eq!(rows.visible[0].id, 4097);
        rows.filter(Some(Level::Info));
        assert!(rows.visible.is_empty());
        rows.query.clear();
        rows.filter(None);
        assert_eq!(rows.visible.len(), CAPACITY);
        assert_eq!(rows.visible[0].id, 4097);
    }
}
