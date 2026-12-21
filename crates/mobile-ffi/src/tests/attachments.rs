use super::{peers::*, *};

#[test]
fn local_inbox_failure_is_not_reported_as_a_decline_or_a_receipt() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&root);
    let source = root.path().join("sample.txt");
    std::fs::write(&source, "data").unwrap();
    let peer = b.host.snapshot().local_id;
    let conflict = root.path().join("recipient/inbox");
    std::fs::write(&conflict, "keep").unwrap();
    std::thread::scope(|scope| {
        let sending = scope.spawn(|| a.host.send_loopback_fixture(peer, &source));
        let pending = until(&b.subscribe(), |s| {
            s.files
                .iter()
                .any(|row| row.status == TransferStatus::Pending)
        });
        let id = pending.files[0].token.clone();
        b.incoming_file(pending.epoch, id.clone(), ReceiveAction::Accept)
            .unwrap();
        assert!(sending.join().unwrap().is_err());
        let failed = until(&b.subscribe(), |s| {
            s.files
                .iter()
                .any(|row| row.token == id && row.status == TransferStatus::StorageFailed)
        });
        assert!(b.open_saved_file(failed.epoch, id).is_err());
        assert_eq!(std::fs::read_to_string(&conflict).unwrap(), "keep");
    });
}

fn choose(panel: &Panel) -> FilePicker {
    let token = panel.tree().unwrap().token;
    assert!(panel.begin_file(token.clone(), 4).is_err());
    let picker = panel.begin_file(token.clone(), 6).unwrap();
    assert!(picker.remaining_ms <= 120000 && picker.remaining_ms > 0);
    assert!(panel.begin_file(token, 6).is_err());
    assert!(panel.tree().is_err());
    assert!(block_on(panel.observe()).unwrap().is_none());
    assert!(block_on(panel.decide_file(picker.token.clone(), true)).is_err());
    picker
}

fn offered(panel: &Panel, data: &[u8]) -> FileOffer {
    let token = choose(panel).token;
    for chunk in data.chunks(65536) {
        panel.append_file(token.clone(), chunk.to_vec()).unwrap();
    }
    let offer = panel
        .finish_file(token.clone(), "测试 01.synra".into())
        .unwrap();
    assert!(panel.append_file(token.clone(), vec![1]).is_err());
    assert!(panel.finish_file(token, "renamed".into()).is_err());
    assert_eq!(panel.send_problem(offer.token.clone()), None);
    assert_eq!(offer.size, data.len() as u64);
    assert_eq!(offer.plugin_id, "@acme/roundtrip");
    offer
}

#[test]
#[ignore = "requires scripts/roundtrip.ps1 -GuestOnly"]
fn only_confirmed_streams_reach_the_file_inbox() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&root);
    let path = std::path::PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").unwrap());
    let key = install(
        &a,
        &path.with_file_name("roundtrip.synra"),
        "@acme/roundtrip",
        false,
    );
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key.clone())).unwrap();
    let token = choose(&panel).token;
    assert_eq!(
        panel.append_file(token.clone(), vec![0; 131073]),
        Err(MobileError::TooLarge)
    );
    assert!(panel.finish_file(token.clone(), "a.txt".into()).is_err());
    block_on(panel.decide_file(token, false)).unwrap();

    let token = choose(&panel).token;
    assert!(panel.finish_file(token.clone(), "../a.txt".into()).is_err());
    block_on(panel.decide_file(token, false)).unwrap();
    let cancel = offered(&panel, &[]);
    block_on(panel.decide_file(cancel.token.clone(), false)).unwrap();
    let hidden = offered(&panel, b"private");
    panel.hide();
    assert!(block_on(panel.decide_file(hidden.token, true)).is_err());
    block_on(panel.refresh()).unwrap();
    assert!(b.snapshot().files.is_empty());

    let data = (0..557075).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    for approve in [false, true] {
        let offer = offered(&panel, &data);
        assert_eq!(offer.peer_id, b.snapshot().local_id);
        assert_eq!(offer.label, "测试 01.synra");
        assert!(block_on(panel.decide_file(cancel.token.clone(), true)).is_err());
        block_on(panel.decide_file(offer.token.clone(), true)).unwrap();
        assert!(block_on(panel.decide_file(offer.token, true)).is_err());
        let pending = until(&b.subscribe(), |s| {
            s.files.iter().any(|f| f.status == TransferStatus::Pending)
        });
        assert!(pending.packages.is_empty());
        let row = pending
            .files
            .iter()
            .find(|f| f.status == TransferStatus::Pending)
            .unwrap();
        assert_eq!(row.received, 0);
        assert_eq!(row.label, "测试 01.synra");
        assert_eq!(row.total, data.len() as u64);
        let epoch = pending.epoch;
        let token = row.token.clone();
        let act = |action| b.incoming_file(epoch.clone(), token.clone(), action);
        assert!(
            b.incoming_package(epoch.clone(), token.clone(), ReceiveAction::Accept)
                .is_err()
        );
        assert!(
            b.incoming_file(a.snapshot().epoch, token.clone(), ReceiveAction::Accept)
                .is_err()
        );
        assert!(act(ReceiveAction::Review).is_err());
        assert!(b.open_saved_file(epoch.clone(), token.clone()).is_err());
        if !approve {
            act(ReceiveAction::Decline).unwrap();
            until(&b.subscribe(), |s| {
                s.files.iter().any(|r| r.status == TransferStatus::Declined)
            });
            continue;
        }
        act(ReceiveAction::Accept).unwrap();
        until(&b.subscribe(), |s| {
            s.files.iter().any(|r| r.status == TransferStatus::Received)
        });
        assert!(act(ReceiveAction::Accept).is_err());
    }
    let late = offered(&panel, b"revoked");
    a.manage(key, ExtensionAction::Revoke).unwrap();
    block_on(smol::future::race(
        async { while panel.changed().await {} },
        async {
            smol::Timer::after(Duration::from_secs(8)).await;
            panic!("revoked panel still observing")
        },
    ));
    assert!(block_on(panel.decide_file(late.token, true)).is_err());
    panel.dismiss();
    a.shutdown().unwrap();
    let old = b.snapshot().epoch;
    b.shutdown().unwrap();
    let host = MobileHost::start(root.path().join("recipient"), Network::Loopback).unwrap();
    assert!(host.saved_files(old, None).is_err());
    let epoch = host.snapshot().epoch;
    let page = host.saved_files(epoch.clone(), None).unwrap();
    assert!(!page.more);
    let files = page.files;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].label, "测试 01.synra");
    let id = files[0].id.clone();
    assert!(
        host.saved_files(epoch.clone(), Some(id.clone()))
            .unwrap()
            .files
            .is_empty()
    );
    let reader = host.open_saved_file(epoch.clone(), id.clone()).unwrap();
    let mut bytes = vec![];
    loop {
        let next = reader.next_chunk().unwrap();
        if next.is_empty() {
            break;
        }
        assert!(next.len() <= 131072);
        bytes.extend_from_slice(&next);
    }
    assert!(bytes == data);
    drop(reader);
    host.remove_saved_file(epoch.clone(), id.clone()).unwrap();
    assert!(host.open_saved_file(epoch.clone(), id).is_err());
    assert!(host.saved_files(epoch, None).unwrap().files.is_empty());
    host.shutdown().unwrap();
}
