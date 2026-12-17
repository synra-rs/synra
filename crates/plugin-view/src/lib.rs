//! Platform-neutral, closed vocabulary for the first single-column plugin surface.
//! Only validated views reach a renderer. There is no markup, style or host command field.
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: u32,
    pub component: Component,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Component {
    Text(String),
    Status(String),
    Button { label: String, enabled: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidView {
    Size,
    DuplicateId,
    InvalidLabel,
    TextBudget,
}

#[derive(Debug, PartialEq, Eq)]
pub struct View(Vec<Node>);

impl View {
    pub const MAX_CHILDREN: usize = 64;
    pub const MAX_BYTES: usize = 64 * 1024;

    /// The initial surface has a single implicit column. No nested layout yet.
    pub fn validate(nodes: Vec<Node>) -> Result<Self, InvalidView> {
        if nodes.is_empty() || nodes.len() > Self::MAX_CHILDREN {
            return Err(InvalidView::Size);
        }
        let mut ids = HashSet::with_capacity(nodes.len());
        let mut remaining = Self::MAX_BYTES;
        for node in &nodes {
            if !ids.insert(node.id) {
                return Err(InvalidView::DuplicateId);
            }
            let (text, max) = match &node.component {
                Component::Text(text) => (text, 4096),
                Component::Status(text) => (text, 128),
                Component::Button { label, .. } => (label, 128),
            };
            if text.is_empty()
                || text.len() > max
                || text.trim().is_empty()
                || text.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
            {
                return Err(InvalidView::InvalidLabel);
            }
            remaining = remaining
                .checked_sub(text.len())
                .ok_or(InvalidView::TextBudget)?;
        }
        Ok(Self(nodes))
    }

    pub fn nodes(&self) -> &[Node] {
        &self.0
    }

    pub fn can_activate(&self, id: u32) -> bool {
        self.0.iter().any(|node| {
            node.id == id && matches!(node.component, Component::Button { enabled: true, .. })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u32, text: &str) -> Node {
        Node {
            id,
            component: Component::Text(text.to_owned()),
        }
    }

    #[test]
    fn rejects_invalid_labels_and_duplicate_ids_before_publishing() {
        for text in [" ", "a\n", "name\u{202e}"] {
            assert_eq!(
                View::validate(vec![line(1, text)]),
                Err(InvalidView::InvalidLabel)
            );
        }
        assert_eq!(
            View::validate(vec![line(1, "a"), line(1, "b")]),
            Err(InvalidView::DuplicateId)
        );
    }

    #[test]
    fn bounds_text_and_child_count_independently() {
        let full = "x".repeat(4096);
        let mut nodes: Vec<_> = (0..16).map(|i| line(i, &full)).collect();
        assert!(View::validate(nodes.clone()).is_ok());
        nodes.push(line(16, "x"));
        assert_eq!(View::validate(nodes), Err(InvalidView::TextBudget));
        assert!(View::validate((0..64).map(|i| line(i, "字")).collect()).is_ok());
        assert_eq!(
            View::validate((0..65).map(|i| line(i, "x")).collect()),
            Err(InvalidView::Size)
        );
    }
}
