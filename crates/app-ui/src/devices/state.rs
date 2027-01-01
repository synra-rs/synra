use super::*;
use std::{
    collections::HashSet,
    sync::{Arc, atomic::AtomicBool},
};
use synra_host::Catalog;

#[derive(Clone, PartialEq)]
pub(super) enum Review {
    One(DeviceId, String),
    All(Vec<(DeviceId, String)>),
}

pub(super) struct Demo {
    cards: Vec<DeviceCard>,
    nearby: Arc<HashSet<DeviceId>>,
    pub list: Devices,
    pub detail: bool,
    pub review: Option<Review>,
}

impl Demo {
    pub fn new() -> Self {
        let names = [
            "荣耀手机",
            "书房电脑",
            "客厅平板",
            "旅行笔记本",
            "小米手机",
            "工作站",
            "备用机",
            "卧室电脑",
            "测试平板",
            "实验室电脑",
            "旧手机",
            "访客电脑",
        ];
        let mut cards = Catalog::Sample(names.len())
            .load(&AtomicBool::new(false))
            .expect("bounded in-memory sample");
        for (i, card) in cards.iter_mut().enumerate() {
            card.display_name = names[i].into();
            card.platform = if i % 2 == 0 { "android" } else { "desktop" }.into();
            card.online = i == 0;
            card.paired = i < 2;
            card.blocked = i == names.len() - 1;
            card.transfer = None;
            card.address = None;
        }
        let nearby = Arc::new([cards[2].device_id, cards[3].device_id].into());
        let mut list = Devices::default();
        list.update(cards.clone().into(), Arc::clone(&nearby));
        Self {
            cards,
            nearby,
            list,
            detail: false,
            review: None,
        }
    }

    pub fn group(&self, card: &DeviceCard) -> Filter {
        Filter::of(card, self.nearby.contains(&card.device_id))
    }

    pub fn seen(&self) -> Vec<(DeviceId, String)> {
        self.cards
            .iter()
            .filter(|d| self.group(d) == Filter::Seen)
            .map(|d| (d.device_id, d.display_name.clone()))
            .collect()
    }

    pub fn review_for(&self, id: Option<DeviceId>) -> Option<Review> {
        let rows = self.seen();
        if let Some(id) = id {
            let (_, name) = rows.into_iter().find(|(key, _)| *key == id)?;
            Some(Review::One(id, name))
        } else {
            (!rows.is_empty()).then_some(Review::All(rows))
        }
    }

    // This page never starts a Host. A scan just marks one sample as nearby.
    pub fn discover(&mut self) -> bool {
        let Some((id, _)) = self.seen().into_iter().next() else {
            return false;
        };
        Arc::make_mut(&mut self.nearby).insert(id);
        self.refresh();
        true
    }

    fn refresh(&mut self) {
        self.list
            .update(self.cards.clone().into(), Arc::clone(&self.nearby));
        if self.list.current().is_none() {
            self.detail = false;
            self.list.select_index(0);
        }
    }

    pub fn confirm(&mut self) -> Option<usize> {
        let target = self.review.take()?;
        let id = match &target {
            Review::One(id, _) => Some(*id),
            Review::All(_) => None,
        };
        if self.review_for(id).as_ref() != Some(&target) {
            return None;
        }
        let before = self.cards.len();
        let nearby = &self.nearby;
        self.cards.retain(|card| {
            id.is_some_and(|key| key != card.device_id)
                || Filter::of(card, nearby.contains(&card.device_id)) != Filter::Seen
        });
        self.refresh();
        Some(before - self.cards.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_clear_keeps_every_protected_group_and_is_single_use() {
        let mut demo = Demo::new();
        demo.list.set_filter(Filter::Paired);
        demo.list.search("荣耀");
        assert_eq!(demo.list.len(), 1);
        demo.review = demo.review_for(None);
        assert_eq!(demo.confirm(), Some(7));
        assert_eq!(demo.confirm(), None);
        assert_eq!(demo.list.total(), 5);
        assert_eq!(demo.list.len(), 1);
        assert!(demo.seen().is_empty());
        assert!(demo.review_for(None).is_none());
    }

    #[test]
    fn scan_and_rename_each_invalidate_an_old_confirmation() {
        let mut demo = Demo::new();
        demo.review = demo.review_for(None);
        assert!(demo.discover());
        assert_eq!(demo.confirm(), None);
        demo.review = demo.review_for(None);
        demo.cards[5].display_name = "改名".into();
        assert_eq!(demo.confirm(), None);
        assert_eq!(demo.list.total(), 12);
    }

    #[test]
    fn single_remove_targets_the_clicked_row_and_preserves_selection() {
        let mut demo = Demo::new();
        let selected = demo.list.current().unwrap().device_id;
        assert!(demo.review_for(Some(selected)).is_none());
        let id = demo.seen()[1].0;
        demo.review = demo.review_for(Some(id));
        assert_eq!(demo.confirm(), Some(1));
        assert!(demo.list.is_selected(selected));
        assert!(demo.list.index_of(id).is_none());
    }
}
