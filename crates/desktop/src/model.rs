pub(crate) mod home;
pub(crate) mod installed;
pub(crate) mod search;
use std::{collections::HashSet, sync::Arc};
use synra_host::{DeviceCard, DeviceId, RequestId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Paired,
    Nearby,
    Seen,
    Blocked,
}

impl Filter {
    fn group(card: &DeviceCard, nearby: &HashSet<DeviceId>) -> Self {
        if card.blocked {
            Self::Blocked
        } else if card.paired {
            Self::Paired
        } else if nearby.contains(&card.device_id) {
            Self::Nearby
        } else {
            Self::Seen
        }
    }
}

#[derive(Default)]
enum Feedback {
    #[default]
    Idle,
    Pending(RequestId),
    Failed(String),
}

#[derive(Default)]
pub struct Devices {
    feedback: Feedback,
    rows: Arc<[DeviceCard]>,
    nearby: Arc<HashSet<DeviceId>>,
    populated: bool,
    keys: Vec<String>,
    visible: Vec<usize>,
    // Valid only for this projection. Rebind by device ID whenever visible rows change.
    selected: Option<usize>,
    query: String,
    pub filter: Filter,
}

impl Devices {
    #[cfg(test)]
    pub fn replace(&mut self, rows: impl Into<Arc<[DeviceCard]>>) {
        self.update(rows.into(), Arc::default());
    }

    /// Returns whether the visible projection had to be rebuilt. An online
    /// or transfer-only refresh replaces the cards without rebuilding the list.
    pub fn update(&mut self, rows: Arc<[DeviceCard]>, nearby: Arc<HashSet<DeviceId>>) -> bool {
        let mut changed = !Arc::ptr_eq(&nearby, &self.nearby)
            && matches!(self.filter, Filter::Nearby | Filter::Seen);
        self.nearby = nearby;
        let selected = self.selected_id();
        let initial = !self.populated;
        if !Arc::ptr_eq(&rows, &self.rows) {
            self.populated |= !rows.is_empty();
            changed |= self.update_keys(&rows);
            self.rows = rows;
        }
        if changed {
            self.refilter(selected, initial);
        }
        changed
    }

    fn update_keys(&mut self, rows: &[DeviceCard]) -> bool {
        let mut changed = rows.len() != self.rows.len();
        self.keys.resize_with(rows.len(), String::new);
        for (i, d) in rows.iter().enumerate() {
            if let Some(old) = self.rows.get(i)
                && old.device_id == d.device_id
                && old.display_name == d.display_name
                && old.platform == d.platform
            {
                changed |= self.filter != Filter::All
                    && (old.paired != d.paired || old.blocked != d.blocked);
                continue;
            }
            self.keys[i] =
                format!("{} {} {}", d.display_name, d.platform, d.device_id).to_lowercase();
            changed = true;
        }
        changed
    }

    pub fn search(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        self.refilter(self.selected_id(), true);
    }

    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.refilter(self.selected_id(), true);
    }

    fn selected_id(&self) -> Option<DeviceId> {
        self.current().map(|d| d.device_id)
    }

    fn refilter(&mut self, selected: Option<DeviceId>, allow_initial: bool) {
        self.visible.clear();
        self.selected = None;
        for (i, card) in self.rows.iter().enumerate() {
            if (self.filter == Filter::All || self.filter == Filter::group(card, &self.nearby))
                && self.keys[i].contains(&self.query)
            {
                if selected == Some(card.device_id) {
                    self.selected = Some(self.visible.len());
                }
                self.visible.push(i);
            }
        }
        if allow_initial && self.selected.is_none() && !self.visible.is_empty() {
            self.selected = Some(0);
        }
        if self.selected_id() != selected {
            self.feedback = Feedback::Idle;
        }
    }

    #[cfg(feature = "smoke")]
    pub(crate) fn summary_bytes(&self) -> (usize, usize) {
        let cards = self
            .rows
            .iter()
            .map(|d| {
                size_of::<DeviceCard>()
                    + d.display_name.len()
                    + d.platform.len()
                    + d.address.as_ref().map_or(0, String::len)
            })
            .sum();
        let keys = self
            .keys
            .iter()
            .map(|key| size_of::<String>() + key.len())
            .sum::<usize>();
        (cards, keys + self.visible.len() * size_of::<usize>())
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn matching<'a>(&'a self, query: &'a str) -> impl Iterator<Item = (usize, &'a DeviceCard)> {
        self.rows
            .iter()
            .enumerate()
            .filter(move |(i, _)| self.keys[*i].contains(query))
    }

    pub fn source(&self, index: usize) -> Option<&DeviceCard> {
        self.rows.get(index)
    }

    pub fn total(&self) -> usize {
        self.rows.len()
    }

    pub fn at(&self, index: usize) -> Option<&DeviceCard> {
        self.visible.get(index).map(|&i| &self.rows[i])
    }

    pub fn current(&self) -> Option<&DeviceCard> {
        self.at(self.position()?)
    }

    pub fn position(&self) -> Option<usize> {
        self.selected
    }

    pub fn index_of(&self, id: DeviceId) -> Option<usize> {
        self.visible
            .iter()
            .position(|&i| self.rows[i].device_id == id)
    }

    pub fn is_selected(&self, id: DeviceId) -> bool {
        self.selected_id() == Some(id)
    }

    pub fn select(&mut self, id: DeviceId) {
        if let Some(index) = self.index_of(id) {
            self.select_index(index);
        }
    }

    /// Returning to the same ID after visiting another device starts a new selection.
    pub fn begin_action(&mut self, id: DeviceId) -> Option<RequestId> {
        if !self.is_selected(id) {
            return None;
        }
        let request = RequestId::new();
        self.feedback = Feedback::Pending(request);
        Some(request)
    }

    pub fn finish_action(&mut self, request: RequestId, error: Option<String>) {
        if matches!(self.feedback, Feedback::Pending(active) if active == request) {
            self.feedback = error.map_or(Feedback::Idle, Feedback::Failed);
        }
    }

    pub fn action_error(&self) -> Option<&str> {
        match &self.feedback {
            Feedback::Failed(error) => Some(error),
            _ => None,
        }
    }

    pub fn step(&mut self, delta: isize) -> Option<usize> {
        let index = self
            .position()
            .map(|i| i.saturating_add_signed(delta))
            .unwrap_or_default();
        self.select_index(index)
    }

    pub fn select_index(&mut self, index: usize) -> Option<usize> {
        let last = self.visible.len().checked_sub(1)?;
        let next = Some(index.min(last));
        if next != self.selected {
            self.feedback = Feedback::Idle;
            self.selected = next;
        }
        self.selected
    }
}

#[cfg(test)]
mod tests;
