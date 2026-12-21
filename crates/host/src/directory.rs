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
            _ => None,
        }
    }
}

impl Snapshot {
    pub fn device_group(&self, card: &DeviceCard) -> Group {
        Group::of(card, self.nearby.contains(&card.device_id))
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
        assert_eq!(Group::of(&card, true), Group::Nearby);
        card.paired = true;
        assert_eq!(Group::of(&card, true).change(), Some(DeviceChange::Forget));
        card.blocked = true;
        assert_eq!(Group::of(&card, true).change(), Some(DeviceChange::Unblock));
    }
}
