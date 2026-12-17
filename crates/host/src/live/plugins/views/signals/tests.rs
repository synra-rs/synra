use super::*;

#[test]
fn resuming_does_not_reauthorize_queued_gestures_or_emit_idle_updates() {
    let (lease, changes) = Signal::new();
    let visible = lease.generation();
    lease.set_suspended(true);
    assert!(!lease.current(visible));
    assert!(!lease.current(lease.generation()));
    lease.dirty();
    assert!(changes.0.is_empty());
    lease.set_suspended(false);
    assert!(!lease.current(visible));
    assert!(lease.current(lease.generation()));
    lease.close();
    assert!(!lease.current(lease.generation()));
}

fn key(name: &str, revision: i64) -> PluginKey {
    PluginKey {
        id: PluginId::parse(name).unwrap(),
        revision,
    }
}

#[test]
fn a_burst_keeps_one_hint_and_a_discard_overrides_a_full_queue() {
    let registry = ViewSignals::default();
    let owner = key("@acme/example", 7);
    let (lease, changes) = Signal::new();
    registry.attach(&owner, &lease, true);
    for _ in 0..10_000 {
        registry.guest(&owner.id, PluginChange::Updated);
    }
    assert_eq!(changes.0.len(), 1);
    assert!(changes.coalesce());
    assert!(changes.0.is_empty());
    registry.transfer(&owner);
    registry.guest(&owner.id, PluginChange::Discarded);
    assert!(lease.discarded());
    assert!(!lease.active());
    assert!(changes.0.is_closed());
    assert!(!smol::block_on(changes.changed()));
}

#[test]
fn progress_requires_the_current_revision_and_read_grant() {
    let registry = ViewSignals::default();
    let owner = key("@acme/example", 9);
    let other = key("@acme/other", 9);
    let (lease, changes) = Signal::new();
    registry.attach(&owner, &lease, false);
    registry.transfer(&owner);
    registry.guest(&other.id, PluginChange::Updated);
    registry.guest(&other.id, PluginChange::Discarded);
    assert!(lease.active());
    assert!(changes.0.is_empty());

    registry.detach(&owner.id);
    registry.attach(&owner, &lease, true);
    registry.transfer(&key("@acme/example", 8));
    registry.transfer(&other);
    assert!(changes.0.is_empty());
    registry.transfer(&owner);
    assert!(changes.0.try_recv().is_ok());
    registry.detach(&owner.id);
    registry.transfer(&owner);
    assert!(changes.0.is_empty());
}
