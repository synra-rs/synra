//! Device list rules operate on one published snapshot. No storage reads.
use crate::{DeviceCard, DeviceChange, DeviceId, Snapshot, rules};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    All,
    Paired,
    Nearby,
    Seen,
    Blocked,
}

impl Group {
    pub fn of(card: &DeviceCard, nearby: bool) -> Self {
        if card.blocked {
            Self::Blocked
        } else if card.paired {
            Self::Paired
        } else if nearby {
            Self::Nearby
        } else {
            Self::Seen
        }
    }

    pub fn change(self) -> Option<DeviceChange> {
        match self {
            Self::Blocked => Some(DeviceChange::Unblock),
            Self::Paired => Some(DeviceChange::Forget),
            Self::Seen => Some(DeviceChange::RemoveHistory),
            Self::Nearby | Self::All => None,
        }
    }
}

impl Snapshot {
    pub fn device_group(&self, card: &DeviceCard) -> Group {
        Group::of(card, self.nearby.contains(&card.device_id))
    }

    pub fn seen_devices(&self) -> impl Iterator<Item = &DeviceCard> {
        self.devices
            .iter()
            .filter(|card| self.device_group(card) == Group::Seen)
    }
}

/// The full unfiltered history the user reviewed, bound to this host session.
#[derive(Clone)]
pub struct SeenHistory {
    epoch: crate::RequestId,
    pub(crate) rows: Vec<(DeviceId, String)>,
}

impl SeenHistory {
    pub fn capture(snapshot: &Snapshot) -> Option<Self> {
        let rows: Vec<_> = snapshot
            .seen_devices()
            .map(|card| (card.device_id, card.display_name.clone()))
            .collect();
        (!snapshot.devices_unavailable() && !rows.is_empty()).then_some(Self {
            epoch: snapshot.epoch,
            rows,
        })
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn matches(&self, snapshot: &Snapshot) -> bool {
        self.epoch == snapshot.epoch
            && !snapshot.devices_unavailable()
            && snapshot
                .seen_devices()
                .map(|card| (card.device_id, &card.display_name))
                .eq(self.rows.iter().map(|(id, name)| (*id, name)))
    }
}

pub fn search_key(name: &str, platform: &str, id: &impl std::fmt::Display) -> String {
    format!("{name} {platform} {id}").to_lowercase()
}

#[derive(Default)]
pub struct Query {
    exact: Option<DeviceId>,
    text: String,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let text = text.trim().to_lowercase();
        Self {
            exact: rules::canonical_id(&text),
            text,
        }
    }

    pub fn matches(&self, id: Option<DeviceId>, key: &str) -> bool {
        match self.exact {
            Some(wanted) => Some(wanted) == id,
            None => key.contains(&self.text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_search_never_matches_a_name_or_platform() {
        let id = DeviceId::new();
        let text = id.to_string();
        let query = Query::new(&format!(" {text} "));
        let key = search_key(&text, &text, &id);
        assert!(query.matches(Some(id), &key));
        assert!(!query.matches(Some(DeviceId::new()), &key));
        assert!(Query::new(&text[..8]).matches(None, &key));
        assert!(Query::new("桌面").matches(None, &search_key("桌面", "pc", &id)));
    }

    #[test]
    fn blocked_relationship_takes_precedence_over_nearby() {
        let mut card = DeviceCard {
            device_id: DeviceId::new(),
            display_name: String::new(),
            platform: "pc".into(),
            paired: false,
            blocked: false,
            online: false,
            address: None,
            transfer: None,
            last_seen_ms: 0,
        };
        assert_eq!(Group::of(&card, false), Group::Seen);
        assert_eq!(
            Group::of(&card, false).change(),
            Some(DeviceChange::RemoveHistory)
        );
        assert_eq!(Group::of(&card, true), Group::Nearby);
        assert_eq!(Group::of(&card, true).change(), None);
        card.paired = true;
        assert_eq!(Group::of(&card, true).change(), Some(DeviceChange::Forget));
        card.blocked = true;
        assert_eq!(Group::of(&card, true).change(), Some(DeviceChange::Unblock));
    }
}
