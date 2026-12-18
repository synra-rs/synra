pub(crate) mod installed;
pub(crate) mod search;
use std::sync::Arc;
use synra_host::{DeviceCard, DeviceId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Paired,
    Seen,
    Blocked,
}

impl Filter {
    pub fn matches(self, card: &DeviceCard) -> bool {
        match self {
            Self::All => true,
            Self::Paired => card.paired,
            Self::Seen => !card.paired && !card.blocked,
            Self::Blocked => card.blocked,
        }
    }
}

#[derive(Default)]
pub struct Devices {
    rows: Arc<[DeviceCard]>,
    keys: Vec<String>,
    visible: Vec<usize>,
    selected: Option<DeviceId>,
    query: String,
    pub filter: Filter,
}

impl Devices {
    pub fn replace(&mut self, rows: impl Into<Arc<[DeviceCard]>>) {
        let rows = rows.into();
        if Arc::ptr_eq(&rows, &self.rows) {
            return;
        }
        let initial = self.rows.is_empty();
        self.keys = rows
            .iter()
            .map(|d| format!("{} {} {}", d.display_name, d.platform, d.device_id).to_lowercase())
            .collect();
        self.rows = rows;
        self.refilter(initial);
    }

    pub fn search(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        self.refilter(true);
    }

    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.refilter(true);
    }

    fn refilter(&mut self, allow_initial: bool) {
        self.visible.clear();
        self.visible
            .extend(self.rows.iter().enumerate().filter_map(|(i, d)| {
                (self.filter.matches(d) && self.keys[i].contains(&self.query)).then_some(i)
            }));
        if self.position().is_none() {
            self.selected = if allow_initial {
                self.at(0).map(|d| d.device_id)
            } else {
                None
            };
        }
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
        self.index_of(self.selected?)
    }

    pub fn index_of(&self, id: DeviceId) -> Option<usize> {
        self.visible
            .iter()
            .position(|&i| self.rows[i].device_id == id)
    }

    pub fn is_selected(&self, id: DeviceId) -> bool {
        self.selected == Some(id)
    }

    pub fn select(&mut self, id: DeviceId) {
        if self.index_of(id).is_some() {
            self.selected = Some(id);
        }
    }

    pub fn step(&mut self, delta: isize) -> Option<usize> {
        let index = self
            .position()
            .map(|i| i.saturating_add_signed(delta))
            .unwrap_or_default()
            .min(self.visible.len().saturating_sub(1));
        self.selected = Some(self.at(index)?.device_id);
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use synra_host::Catalog;
    fn sample() -> Vec<DeviceCard> {
        Catalog::Sample(8).load(&AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn refresh_tracks_id_and_does_not_retarget_after_deletion() {
        let mut rows = sample();
        let mut list = Devices::default();
        list.replace(rows.clone());
        let id = rows[1].device_id;
        list.select(id);
        rows.reverse();
        list.replace(rows.clone());
        assert_eq!(list.current().unwrap().device_id, id);
        rows.retain(|d| d.device_id != id);
        list.replace(rows);
        list.select(id);
        assert!(list.current().is_none());
    }

    #[test]
    fn searches_names_platform_and_identifiers_within_filter() {
        let mut list = Devices::default();
        list.replace(sample());
        list.search("手机");
        assert_eq!(list.len(), 1);
        list.set_filter(Filter::Paired);
        assert_eq!(list.len(), 0);
        assert!(list.step(1).is_none());
        list.search("aNDroiD");
        assert_eq!(list.len(), 2);
        let id = list.at(1).unwrap().device_id;
        list.search(&id.to_string());
        assert_eq!(list.current().unwrap().device_id, id);
        list.set_filter(Filter::Seen);
        assert!(list.current().is_none());
    }
}
