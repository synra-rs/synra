use super::{peers::*, *};
use std::{fs, thread};

fn incoming(host: &MobileHost, status: TransferStatus) -> IncomingTransfer {
    let matches = |p: &IncomingTransfer| p.status == status;
    until(&host.subscribe(), |s| s.packages.iter().any(matches))
        .packages
        .into_iter()
        .find(matches)
        .unwrap()
}

#[test]
#[ignore = "requires SYNRA_HOTKEY_PACKAGE"]
fn accepting_sync_installs_and_activates_with_local_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    let key = hotkey(&a, false);
    let prepare = || a.prepare_sync(key.clone(), b.snapshot().local_id);
    let cancelled = prepare().unwrap();
    assert_eq!(a.sync_problem("wrong".into()), Some(SendProblem::Expired));
    assert_eq!(a.sync_problem(cancelled.token.clone()), None);
    assert_eq!(cancelled.peer_id, b.snapshot().local_id);
    assert_eq!(cancelled.plugin_id, key.id);
    assert!(cancelled.remaining_ms > 0 && cancelled.remaining_ms <= 120000);
    assert!(prepare().is_err());
    a.decide_sync(cancelled.token.clone(), false).unwrap();
    assert_eq!(
        a.decide_sync(cancelled.token, true),
        Err(MobileError::Stale)
    );
    assert!(b.snapshot().packages.is_empty());

    for (inspect, install) in [(false, false), (true, false), (true, true)] {
        let offer = prepare().unwrap();
        let sender = a.clone();
        let join = thread::spawn(move || sender.decide_sync(offer.token, true));
        let row = incoming(&b, TransferStatus::Pending);
        assert_eq!(row.peer_id, a.snapshot().local_id);
        assert_eq!(row.received, 0);
        assert!(row.label.contains(&key.id));
        let act = |action| b.incoming_package(b.snapshot().epoch, row.token.clone(), action);
        assert!(act(ReceiveAction::Review).is_err());
        assert_eq!(
            b.incoming_package(a.snapshot().epoch, row.token.clone(), ReceiveAction::Accept),
            Err(MobileError::Stale)
        );
        assert_eq!(
            b.incoming_file(b.snapshot().epoch, row.token.clone(), ReceiveAction::Accept),
            Err(MobileError::Stale)
        );
        assert!(act(ReceiveAction::Install).is_err());
        if inspect {
            act(ReceiveAction::Accept).unwrap();
            let candidate = incoming(&b, TransferStatus::Reviewing);
            assert_eq!(candidate.token, row.token);
            let review = candidate.review.unwrap();
            assert_eq!(review.fingerprint, card(&a, |_| true).fingerprint);
            assert!(!review.grants.is_empty());
            assert_eq!(
                b.incoming_file(
                    b.snapshot().epoch,
                    row.token.clone(),
                    ReceiveAction::Install
                ),
                Err(MobileError::Stale)
            );
        }
        if install {
            approve_install(&b, &row.token);
            join.join().unwrap().unwrap();
        } else {
            act(ReceiveAction::Decline).unwrap();
            assert_eq!(join.join().unwrap(), Err(MobileError::SyncDeclined));
            until(&b.subscribe(), |s| {
                s.packages
                    .iter()
                    .any(|p| p.token == row.token && p.status == TransferStatus::Declined)
            });
            assert!(b.library().installed.is_empty());
        }
        assert!(act(ReceiveAction::Accept).is_err());
    }
    let receipt = incoming(&b, TransferStatus::Received);
    assert!(
        b.saved_files(b.snapshot().epoch, None)
            .unwrap()
            .files
            .is_empty()
    );
    assert!(
        b.open_saved_file(b.snapshot().epoch, receipt.token.clone())
            .is_err()
    );
    assert_eq!(receipt.received, receipt.total);
    assert!(b.library().review.is_none());
    let state = b.host.snapshot();
    let file = state
        .transfers
        .iter()
        .find(|t| t.id.to_string() == receipt.token)
        .unwrap()
        .saved_path
        .as_deref()
        .unwrap();
    let original = std::env::var_os("SYNRA_HOTKEY_PACKAGE").unwrap();
    assert!(
        fs::read(original).unwrap() == fs::read(file).unwrap(),
        "sync changed package bytes"
    );
    let installed = card(&b, |p| p.active);
    assert_eq!(installed.fingerprint, card(&a, |_| true).fingerprint);
    assert!(
        installed
            .permissions
            .iter()
            .all(|p| p.granted == p.available)
    );
    assert!(installed.approved && installed.enabled && installed.active);
    assert!(prepare().is_err());
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1 -GuestOnly"]
fn guest_prompt_belongs_to_the_current_page() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    let path = std::path::PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").unwrap());
    let key = install(
        &a,
        &path.with_file_name("roundtrip.synra"),
        "@acme/roundtrip",
        false,
    );
    let panel = block_on(a.open_panel(key.clone())).unwrap();
    let click = |node| block_on(panel.dispatch(panel.tree().unwrap().token, node, None));
    let request = || {
        let prior = a.host.plugin_events().unwrap().1.delivered;
        click(7).unwrap();
        let start = std::time::Instant::now();
        while a.host.plugin_events().unwrap().1.delivered == prior {
            assert!(start.elapsed() < Duration::from_secs(7));
            thread::sleep(Duration::from_millis(10));
        }
        block_on(panel.refresh()).unwrap();
        click(9).unwrap().sync_offer.unwrap()
    };
    let first = request();
    assert_eq!(first.peer_id, b.snapshot().local_id);
    assert!(a.decide_sync(first.token.clone(), true).is_err());
    panel.decide_sync(first.token, false).unwrap();
    let second = request();
    panel.hide();
    assert_eq!(
        panel.decide_sync(second.token, true),
        Err(MobileError::Stale)
    );
    block_on(panel.refresh()).unwrap();
    let offer = request();
    let sender = panel.clone();
    let join = thread::spawn(move || sender.decide_sync(offer.token, true));
    let task = incoming(&b, TransferStatus::Pending);
    b.incoming_package(
        b.snapshot().epoch,
        task.token.clone(),
        ReceiveAction::Accept,
    )
    .unwrap();
    approve_install(&b, &task.token);
    join.join().unwrap().unwrap();
    incoming(&b, TransferStatus::Received);
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
