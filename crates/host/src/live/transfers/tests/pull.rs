use super::*;
use crate::live::plugins::PluginKey;

fn pending() -> (Desk, Transfer, Cancellation) {
    let desk = Desk::new(async_channel::bounded(1).0, super::super::Alerts::load(&[]));
    let socket = Cancellation::new();
    let mut request = task();
    request.file = Some(super::super::Delivery::new(
        PluginKey {
            id: synra_protocol::PluginId::parse("@test/pull").unwrap(),
            revision: 1,
        },
        true,
    ));
    request.status = Requesting;
    assert!(desk.register(request.clone(), socket.clone()));
    (desk, request, socket)
}

#[test]
fn incoming_offers_never_consume_or_reopen_an_active_request() {
    let (desk, request, _) = pending();
    let mut other = task();
    other.peer = request.peer;
    assert!(desk.register(other.clone(), Cancellation::new()));
    assert!(desk.decide(Accept(request.id)).is_err());
    let bind = |peer, remote| desk.bind_response(request.id, peer, remote, "notes.txt".into(), 30);
    assert!(bind(other.peer, other.remote).is_err());
    assert!(bind(DeviceId::new(), TransferId::new()).is_err());
    assert_eq!(desk.snapshot()[0].status, Requesting);
    assert_eq!(desk.snapshot()[1].status, Pending);
    bind(request.peer, TransferId::new()).unwrap();
    assert!(bind(request.peer, TransferId::new()).is_err());
    assert_eq!(desk.snapshot()[0].status, Receiving);
    desk.decide(Cancel(request.id)).unwrap();
    assert_eq!(desk.finish(request.id, None), Some(Cancelled));
    assert_eq!(desk.snapshot()[0].status, Pending);
    assert!(bind(request.peer, TransferId::new()).is_err());
}

#[test]
fn waiting_can_be_cancelled_unpaired_or_expired_without_publishing_a_file() {
    for unpair in [true, false] {
        let (desk, row, socket) = pending();
        if unpair {
            desk.interrupt(Some(row.peer));
        } else {
            desk.decide(Cancel(row.id)).unwrap();
        }
        assert!(socket.is_cancelled());
        assert!(
            desk.bind_response(row.id, row.peer, TransferId::new(), row.file_name, 1)
                .is_err()
        );
        assert_eq!(desk.finish(row.id, None), Some(Cancelled));
        assert!(desk.snapshot()[0].saved_path.is_none());
    }

    let (_, mut expired, _) = pending();
    expired.deadline = Instant::now();
    let desk = Desk::new(async_channel::bounded(1).0, super::super::Alerts::load(&[]));
    assert!(desk.register(expired.clone(), Cancellation::new()));
    assert!(
        desk.bind_response(
            expired.id,
            expired.peer,
            TransferId::new(),
            expired.file_name,
            1
        )
        .is_err()
    );
    assert_eq!(desk.finish(expired.id, None), Some(Expired));
}
