use super::*;
use crate::view::{Component, Node, Tree};

fn draft() -> Result<View, InvalidView> {
    let button = |id, enabled| Node {
        id,
        component: Component::Button {
            label: "继续".into(),
            enabled,
            binding: "next".into(),
        },
    };
    Tree {
        root: 0,
        nodes: vec![
            Node {
                id: 0,
                component: Component::Column(Box::new([1, 2, 3])),
            },
            Node {
                id: 1,
                component: Component::Status("等待".into()),
            },
            button(2, true),
            button(3, false),
        ],
    }
    .validate(&["next"])
}

fn refresh(session: &mut ViewSession) -> Activation {
    let ticket = session.begin_read();
    session.publish(ticket, draft()).unwrap();
    session.activation(2).unwrap()
}

#[test]
fn only_the_current_enabled_control_can_fire_once() {
    let mut a = ViewSession::default();
    let mut b = ViewSession::default();
    let click = refresh(&mut a);
    let other = refresh(&mut b);
    for id in [0, 1, 3, 4] {
        assert!(a.activation(id).is_none());
    }
    assert_eq!(a.take_activation(&other), None);
    assert_eq!(b.take_activation(&click), None);
    assert_eq!(a.take_activation(&click), Some("next"));
    assert_eq!(a.take_activation(&click), None);
    assert!(a.activation(2).is_none());
    let old = refresh(&mut a);
    let current = refresh(&mut a);
    assert_eq!(a.take_activation(&old), None);
    assert_eq!(a.take_activation(&current), Some("next"));
}

#[test]
fn failed_refresh_keeps_only_inert_data_and_can_recover() {
    let mut session = ViewSession::default();
    let fail = |session: &mut ViewSession| {
        let ticket = session.begin_read();
        let invalid = Tree {
            root: 1,
            nodes: vec![],
        }
        .validate(&[]);
        assert_eq!(
            session.publish(ticket, invalid),
            Err(PublicationError::Invalid(InvalidView::Size))
        );
    };
    fail(&mut session);
    assert!(session.view().is_none());
    let stale = refresh(&mut session);
    fail(&mut session);
    assert!(session.view().is_some());
    assert!(session.activation(2).is_none());
    assert_eq!(session.take_activation(&stale), None);
    let click = refresh(&mut session);
    assert_eq!(session.take_activation(&click), Some("next"));
}

#[test]
fn overlapping_reads_ignore_out_of_order_success_and_failure() {
    let mut session = ViewSession::default();
    let stale = refresh(&mut session);
    let first = session.begin_read();
    let second = session.begin_read();
    let latest = session.begin_read();
    assert_eq!(session.take_activation(&stale), None);
    assert_eq!(
        session.publish(first, draft()),
        Err(PublicationError::Superseded)
    );
    session.publish(latest, draft()).unwrap();
    let click = session.activation(2).unwrap();
    assert_eq!(
        session.publish(second, Err(InvalidView::Depth)),
        Err(PublicationError::Superseded)
    );
    assert_eq!(session.take_activation(&click), Some("next"));
}

#[test]
fn close_invalidates_pending_reads_and_queued_clicks_even_after_reopen() {
    let mut session = ViewSession::default();
    let click = refresh(&mut session);
    session.revoke();
    assert!(session.view().is_none());
    assert_eq!(session.take_activation(&click), None);
    let old = session.begin_read();
    session.revoke();
    let new = session.begin_read();
    assert_eq!(
        session.publish(old, draft()),
        Err(PublicationError::Superseded)
    );
    assert!(session.view().is_none());
    session.publish(new, draft()).unwrap();
    assert_eq!(session.take_activation(&click), None);
    assert!(session.activation(2).is_some());
}
