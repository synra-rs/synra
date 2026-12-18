use super::*;

#[test]
fn resuming_does_not_reauthorize_queued_gestures_or_emit_idle_updates() {
    let (lease, changes) = Signal::new();
    let visible = lease.generation();
    lease.set_suspended(true);
    assert!(!lease.current(visible));
    assert!(!lease.current(lease.generation()));
    lease.dirty();
    assert!(changes.hints.is_empty());
    lease.set_suspended(false);
    assert!(!lease.current(visible));
    assert!(lease.current(lease.generation()));
    lease.close();
    assert!(!lease.current(lease.generation()));
}

#[test]
fn closing_interrupts_an_unfinished_read_and_wins_over_a_ready_result() {
    use smol::future::{block_on, pending, poll_once};
    use std::pin::pin;

    block_on(async {
        let (lease, changes) = Signal::new();
        let mut read = pin!(changes.while_active(pending::<()>()));
        assert!(poll_once(read.as_mut()).await.is_none());
        lease.dirty();
        assert!(poll_once(read.as_mut()).await.is_none());
        assert_eq!(changes.hints.len(), 1);
        lease.close();
        assert_eq!(poll_once(read.as_mut()).await, Some(None));
        assert_eq!(changes.while_active(async { 42 }).await, None);
        assert!(!changes.changed().await);
    });
}

#[test]
fn an_abandoned_lease_does_not_keep_a_reader_alive() {
    let (lease, changes) = Signal::new();
    drop(lease);
    assert!(changes.hints.is_closed());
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
    assert_eq!(changes.hints.len(), 1);
    assert!(changes.coalesce());
    assert!(changes.hints.is_empty());
    registry.transfer(&owner);
    registry.guest(&owner.id, PluginChange::Discarded);
    assert!(lease.discarded());
    assert!(!lease.active());
    assert!(changes.hints.is_closed());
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
    assert!(changes.hints.is_empty());

    registry.detach(&owner.id);
    registry.attach(&owner, &lease, true);
    registry.transfer(&key("@acme/example", 8));
    registry.transfer(&other);
    assert!(changes.hints.is_empty());
    registry.transfer(&owner);
    assert!(changes.hints.try_recv().is_ok());
    registry.detach(&owner.id);
    registry.transfer(&owner);
    assert!(changes.hints.is_empty());
}

#[test]
fn one_deadline_survives_a_normal_hint_and_can_be_replaced_or_closed() {
    use std::time::Duration;
    use synra_plugin_host::host_calls::monotonic_ms;
    let (lease, changes) = Signal::new();
    let next = || {
        smol::block_on(smol::future::race(changes.changed(), async {
            smol::Timer::after(Duration::from_secs(2)).await;
            panic!("deadline lost");
        }))
    };
    assert!(lease.refresh_at(u64::MAX).is_err());
    lease.refresh_at(monotonic_ms() + 30_000).unwrap();
    lease.refresh_at(monotonic_ms()).unwrap();
    lease.dirty();
    assert!(next());
    assert!(next());
    let quiet = smol::block_on(smol::future::race(changes.changed(), async {
        smol::Timer::after(Duration::from_millis(20)).await;
        false
    }));
    assert!(!quiet, "a deadline is not an interval");
    lease.refresh_at(monotonic_ms()).unwrap();
    lease.close();
    assert!(!next());
}

#[test]
fn replacing_a_deadline_interrupts_an_existing_wait() {
    use std::time::Duration;
    use synra_plugin_host::host_calls::monotonic_ms;
    let (lease, changes) = Signal::new();
    lease.refresh_at(monotonic_ms() + 30_000).unwrap();
    smol::block_on(smol::future::race(
        async {
            let (_, fired) = smol::future::zip(
                async {
                    smol::Timer::after(Duration::from_millis(10)).await;
                    lease.refresh_at(monotonic_ms() + 20).unwrap();
                },
                changes.changed(),
            )
            .await;
            assert!(fired);
        },
        async {
            smol::Timer::after(Duration::from_secs(2)).await;
            panic!("replacement did not wake the observer");
        },
    ));
}
#[test]
fn concurrent_deadlines_are_ordered_coalesced_and_cancellable() {
    use std::time::Duration;
    use synra_plugin_host::host_calls::monotonic_ms;
    let (lease, changes) = Signal::new();
    let now = monotonic_ms();
    lease.refresh_schedule(&[now + 100, now, now]).unwrap();
    assert!(lease.refresh_schedule(&[now; 17]).is_err());
    smol::block_on(smol::future::race(
        async {
            assert!(changes.changed().await);
            assert!(changes.changed().await);
            assert!(monotonic_ms() >= now + 100);
        },
        async {
            smol::Timer::after(Duration::from_secs(3)).await;
            panic!("lost later deadline");
        },
    ));
    lease.refresh_schedule(&[now]).unwrap();
    lease.refresh_schedule(&[]).unwrap();
    assert!(!smol::block_on(smol::future::race(
        changes.changed(),
        async {
            smol::Timer::after(Duration::from_millis(20)).await;
            false
        }
    )));
}
