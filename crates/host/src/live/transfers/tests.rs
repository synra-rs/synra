use std::{path::PathBuf, time::Duration};

use synra_core::supervisor::Cancellation;

use super::{
    Desk, DeviceId, Instant, RequestId, Transfer, TransferAction::*, TransferId, TransferState::*,
};

fn task() -> Transfer {
    Transfer {
        id: RequestId::new(),
        peer: DeviceId::new(),
        remote: TransferId::new(),
        peer_name: "Studio".into(),
        address: std::net::Ipv4Addr::LOCALHOST.into(),
        file_name: "notes.txt".into(),
        total: 30,
        received: 0,
        deadline: Instant::now() + Duration::from_secs(10),
        status: Pending,
        started_at: time::OffsetDateTime::UNIX_EPOCH,
        saved_path: None,
        bundle: None,
    }
}

#[test]
fn expiry_refuses_approval_even_if_no_one_is_subscribed() {
    let ledger = Desk::new(async_channel::bounded(1).0, super::Alerts::load(&[]));
    let mut row = task();
    row.deadline = Instant::now();
    let id = row.id;
    assert!(ledger.register(row, Cancellation::new()));
    assert!(ledger.decide(Accept(id)).is_err());
    assert!(!ledger.wait(id, None));
    ledger.finish(id, None);
    assert_eq!(ledger.snapshot()[0].status, Expired);
    assert!(ledger.decide(Decline(id)).is_err());
}

#[test]
fn a_remote_id_is_scoped_to_one_peer_and_the_queue_reserves_a_pairing_slot() {
    let ledger = Desk::new(async_channel::bounded(1).0, super::Alerts::load(&[]));
    let first = task();
    assert!(ledger.register(first.clone(), Cancellation::new()));
    let mut duplicate = first.clone();
    duplicate.id = RequestId::new();
    assert!(!ledger.register(duplicate, Cancellation::new()));
    let mut other = task();
    other.remote = first.remote;
    assert!(ledger.register(other.clone(), Cancellation::new()));
    assert!(ledger.register(task(), Cancellation::new()));
    assert!(!ledger.register(task(), Cancellation::new()));
    ledger.interrupt(Some(first.peer));
    assert!(ledger.decide(Accept(first.id)).is_err());
    assert!(ledger.decide(Accept(other.id)).is_ok());
    let rows = ledger.snapshot();
    assert_eq!(rows[0].status, Cancelling);
    assert_eq!(rows[1].status, Receiving);
    assert_eq!(rows[2].status, Pending);
}

#[test]
fn coalescing_never_loses_an_active_question_and_recent_results_are_bounded() {
    let (notify, queue) = async_channel::bounded(1);
    let ledger = Desk::new(notify, super::Alerts::load(&[]));
    let pending = task();
    assert!(ledger.register(pending.clone(), Cancellation::new()));
    let mut newest = None;
    for _ in 0..64 {
        let row = task();
        let id = row.id;
        assert!(ledger.register(row, Cancellation::new()));
        ledger.decide(Accept(id)).unwrap();
        ledger.progress(id, 15);
        ledger.finish(id, Some(PathBuf::from("received")));
        newest = Some(id);
    }
    assert_eq!(queue.len(), 1);
    let rows = ledger.snapshot();
    assert_eq!(rows.len(), 33);
    assert_eq!(rows[0].id, pending.id);
    assert_eq!(Some(rows[1].id), newest);
    assert!(
        rows[1..]
            .iter()
            .all(|r| r.status == Received && r.total == r.received)
    );
}
