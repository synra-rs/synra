pub(crate) mod home;
pub(crate) mod installed;
pub(crate) mod search;
use std::{collections::HashSet, sync::Arc};
use synra_host::{DeviceCard, DeviceId};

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
pub struct Devices {
    rows: Arc<[DeviceCard]>,
    nearby: Arc<HashSet<DeviceId>>,
    populated: bool,
    keys: Vec<String>,
    visible: Vec<usize>,
    selected: Option<DeviceId>,
    query: String,
    pub filter: Filter,
}

impl Devices {
    #[cfg(test)]
    pub fn replace(&mut self, rows: impl Into<Arc<[DeviceCard]>>) {
        self.update(rows.into(), Arc::default());
    }

    pub fn update(&mut self, rows: Arc<[DeviceCard]>, nearby: Arc<HashSet<DeviceId>>) {
        let changed = !Arc::ptr_eq(&nearby, &self.nearby);
        self.nearby = nearby;
        if Arc::ptr_eq(&rows, &self.rows) {
            if changed && matches!(self.filter, Filter::Nearby | Filter::Seen) {
                self.refilter(false);
            }
            return;
        }
        let initial = !self.populated;
        self.populated |= !rows.is_empty();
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
                ((self.filter == Filter::All || self.filter == Filter::group(d, &self.nearby))
                    && self.keys[i].contains(&self.query))
                .then_some(i)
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
    fn empty_refresh_does_not_retarget_removed_selection() {
        let rows = sample();
        let mut list = Devices::default();
        list.replace(rows.clone());
        assert!(list.current().is_some());
        list.replace(Vec::new());
        list.replace(rows[1..].to_vec());
        assert!(list.current().is_none());
        list.step(1);
        assert_eq!(list.current().unwrap().device_id, rows[1].device_id);
    }

    #[test]
    fn discovery_refresh_alone_moves_only_unpaired_devices() {
        let mut rows = sample();
        rows.truncate(4);
        for d in &mut rows {
            d.paired = false;
            d.blocked = false;
        }
        rows[0].blocked = true;
        rows[1].paired = true;
        let rows: Arc<[DeviceCard]> = rows.into();
        let recent = rows[..3].iter().map(|d| d.device_id).collect();
        let mut list = Devices::default();
        list.update(rows.clone(), Arc::new(recent));
        for (i, filter) in [
            Filter::Blocked,
            Filter::Paired,
            Filter::Nearby,
            Filter::Seen,
        ]
        .into_iter()
        .enumerate()
        {
            list.set_filter(filter);
            assert_eq!(list.len(), 1);
            assert!(list.is_selected(rows[i].device_id));
        }
        list.set_filter(Filter::Nearby);
        list.update(rows.clone(), Arc::default());
        assert!(list.current().is_none());
        assert_eq!(list.len(), 0);
        list.set_filter(Filter::Seen);
        assert_eq!(list.len(), 2);
        list.search(&rows[2].device_id.to_string());
        assert_eq!(list.len(), 1);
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
