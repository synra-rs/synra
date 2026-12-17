use std::sync::{Arc, Weak};
use synra_plugin_view::{InvalidView, Node, View};

/// Local handle captured by a renderer callback. Never passed into a plugin.
#[derive(Clone)]
pub struct Activation {
    publication: Weak<()>,
    node: u32,
}

/// Each published view has its own identity even after closing and reopening the same plugin.
#[derive(Default)]
pub struct ViewSession {
    active: Option<(Arc<()>, View)>,
}

impl ViewSession {
    pub fn publish(&mut self, nodes: Vec<Node>) -> Result<(), InvalidView> {
        // On validation failure leave no stale actions live.
        self.revoke();
        self.active = Some((Arc::new(()), View::validate(nodes)?));
        Ok(())
    }

    pub fn view(&self) -> Option<&View> {
        self.active.as_ref().map(|(_, view)| view)
    }

    pub fn activation(&self, node: u32) -> Option<Activation> {
        let (publication, view) = self.active.as_ref()?;
        view.can_activate(node).then(|| Activation {
            publication: Arc::downgrade(publication),
            node,
        })
    }

    /// Resolve only a current, enabled button. This does not grant any system capability.
    pub fn resolve(&self, event: &Activation) -> Option<u32> {
        let (publication, view) = self.active.as_ref()?;
        (Arc::ptr_eq(publication, &event.publication.upgrade()?) && view.can_activate(event.node))
            .then_some(event.node)
    }

    pub fn revoke(&mut self) {
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synra_plugin_view::Component;

    fn nodes() -> Vec<Node> {
        vec![
            Node {
                id: 1,
                component: Component::Status("等待".into()),
            },
            Node {
                id: 2,
                component: Component::Button {
                    label: "继续".into(),
                    enabled: true,
                },
            },
            Node {
                id: 3,
                component: Component::Button {
                    label: "暂停".into(),
                    enabled: false,
                },
            },
        ]
    }

    #[test]
    fn click_cannot_cross_publications_or_sessions() {
        let mut a = ViewSession::default();
        let mut b = ViewSession::default();
        a.publish(nodes()).unwrap();
        b.publish(nodes()).unwrap();
        let click = a.activation(2).unwrap();
        assert_eq!(a.resolve(&click), Some(2));
        assert_eq!(b.resolve(&click), None);
        for id in [1, 3, 4] {
            assert!(a.activation(id).is_none());
        }
        a.publish(nodes()).unwrap();
        assert_eq!(a.resolve(&click), None);
        let click = a.activation(2).unwrap();
        a.revoke();
        assert!(a.view().is_none());
        assert_eq!(a.resolve(&click), None);
        a.publish(nodes()).unwrap();
        assert_eq!(a.resolve(&click), None);
        let click = a.activation(2).unwrap();
        assert!(a.publish(Vec::new()).is_err());
        assert_eq!(a.resolve(&click), None);
    }
}
