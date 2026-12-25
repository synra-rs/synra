//! Optional styling for protocol-1 columns. A hint cannot add or hide controls,
//! change labels, or authorize input. Unrecognized layouts retain normal rendering.
use crate::view::{Component, MAX_NODES, View};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewRole {
    Section,
    Device,
    Action,
    Copy,
    Paste,
    Download,
    Upload,
    Feedback,
    Progress(u8),
}

#[derive(Default)]
pub(crate) struct Presentation(HashMap<u32, ViewRole>);

impl Presentation {
    // One hint per role, with stable node IDs. Never parse arbitrary guest markup.
    pub(crate) fn parse(hints: &[String]) -> Self {
        let mut roles = HashMap::new();
        for hint in hints.iter().take(MAX_NODES) {
            let Some((name, ids)) = hint
                .strip_prefix("view.v1.")
                .and_then(|s| s.split_once(':'))
            else {
                continue;
            };
            let role = match name {
                "section" => ViewRole::Section,
                "device" => ViewRole::Device,
                "action" => ViewRole::Action,
                "copy" => ViewRole::Copy,
                "paste" => ViewRole::Paste,
                "download" => ViewRole::Download,
                "upload" => ViewRole::Upload,
                "feedback" => ViewRole::Feedback,
                "progress" => ViewRole::Progress(0),
                _ => continue,
            };
            for item in ids.split(',') {
                let Ok(id) = item.parse::<u32>() else {
                    return Self::default();
                };
                if roles.len() >= MAX_NODES || roles.insert(id, role).is_some() {
                    return Self::default();
                }
            }
        }
        Self(roles)
    }

    pub(crate) fn role(&self, view: &View, id: u32) -> Option<ViewRole> {
        let role = *self.0.get(&id)?;
        match (role, view.component(id)?) {
            (ViewRole::Feedback, Component::Text(_) | Component::Status(_)) => Some(role),
            (ViewRole::Progress(_), Component::Status(label)) => {
                let value = label.strip_suffix('%')?.parse::<u8>().ok()?;
                (value <= 100).then_some(ViewRole::Progress(value))
            }
            (ViewRole::Feedback | ViewRole::Progress(_), _) => None,
            (ViewRole::Section, Component::Column(ids)) => (ids.len() >= 2
                && matches!(view.component(*ids.first()?), Some(Component::Text(_))))
            .then_some(role),
            (_, Component::Column(ids)) => {
                let (first, rest) = ids.split_first()?;
                let (detail, actions) = rest.split_first()?;
                if !matches!(
                    view.component(*first)?,
                    Component::Text(_)
                        | Component::Status(_)
                        | Component::Button { .. }
                        | Component::SelectFile { .. }
                        | Component::RequestFile { .. }
                ) || !matches!(
                    view.component(*detail)?,
                    Component::Text(_) | Component::Status(_)
                ) {
                    return None;
                }
                actions
                    .iter()
                    .all(|&node| {
                        matches!(
                            view.component(node),
                            Some(Component::Button { .. } | Component::Status(_))
                        )
                    })
                    .then_some(role)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Node, Tree};

    #[test]
    fn hints_are_optional_and_cannot_promote_invalid_content() {
        let view = Tree {
            root: 1,
            nodes: vec![
                Node {
                    id: 1,
                    component: Component::Column(vec![2, 3, 4].into()),
                },
                Node {
                    id: 2,
                    component: Component::Text("Title".into()),
                },
                Node {
                    id: 3,
                    component: Component::Status("64%".into()),
                },
                Node {
                    id: 4,
                    component: Component::Status("101%".into()),
                },
            ],
        }
        .validate(&[])
        .unwrap();
        let hints = ["cpu-heavy", "view.v1.section:1,2", "view.v1.progress:3,4"].map(String::from);
        let p = Presentation::parse(&hints);
        assert_eq!(p.role(&view, 1), Some(ViewRole::Section));
        assert_eq!(p.role(&view, 2), None);
        assert_eq!(p.role(&view, 3), Some(ViewRole::Progress(64)));
        assert_eq!(p.role(&view, 4), None);
        assert_eq!(view.activation(3), None);
        for bad in [
            "view.v1.action:1,1",
            "view.v1.action:x",
            "view.v2.section:1",
        ] {
            assert_eq!(Presentation::parse(&[bad.into()]).role(&view, 1), None);
        }
        assert_eq!(Presentation::default().role(&view, 1), None);
    }
}
