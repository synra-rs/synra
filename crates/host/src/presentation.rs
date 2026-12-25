//! Resolve typed component roles without parsing manifest hints or display text.
use crate::view::{Component, GroupRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewRole {
    Section,
    ItemList,
    Menu,
    Device,
    Action,
    Copy,
    Paste,
    Download,
    Upload,
    Feedback,
    Progress(u8),
}

impl ViewRole {
    pub(crate) fn resolve(component: &Component) -> Option<Self> {
        Some(match component {
            Component::Feedback(_) => Self::Feedback,
            Component::Progress(value) => Self::Progress(*value),
            Component::Group { role, .. } => match role {
                GroupRole::Section => Self::Section,
                GroupRole::ItemList => Self::ItemList,
                GroupRole::Menu => Self::Menu,
                GroupRole::ActionRow => Self::Action,
                GroupRole::Device => Self::Device,
                GroupRole::Copy => Self::Copy,
                GroupRole::Paste => Self::Paste,
                GroupRole::Upload => Self::Upload,
                GroupRole::Download => Self::Download,
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_typed_progress_node_is_a_meter() {
        assert_eq!(
            ViewRole::resolve(&Component::Progress(64)),
            Some(ViewRole::Progress(64))
        );
        assert_eq!(ViewRole::resolve(&Component::Status("64%".into())), None);
    }
}
