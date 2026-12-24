use super::*;
use crate::live::test_session::{Session, wait_for};
use gpui::TestAppContext;
use std::fs;
use synra_host::{PairingAction, TransferState};

#[gpui::test]
fn inbox_rechecks_missing_files_and_discards_closed_pages(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Home);
    let id = RequestId::new();
    let dir = session
        .temp
        .path()
        .join("inbox")
        .join(format!("received-{id}"));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("file-hello.txt");
    fs::write(&path, "hello").unwrap();
    let window = session.window;
    window
        .update(cx, |view, w, cx| view.browse_inbox(Browse::First, w, cx))
        .unwrap();
    cx.run_until_parked();
    fs::remove_file(path).unwrap();
    window
        .update(cx, |view, w, cx| {
            let inbox = view.live.inbox.as_ref().unwrap();
            assert_eq!(inbox.files[0].id, id);
            assert_eq!(inbox.files[0].size, 5);
            view.reveal_saved(id, w, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, w, cx| {
            assert!(matches!(
                view.live.inbox.as_ref().unwrap().error,
                Some(Failure::Missing)
            ));
            view.browse_inbox(Browse::First, w, cx);
            view.navigate(Page::Devices, w, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .read_with(cx, |view, _| assert!(view.live.inbox.is_none()))
        .unwrap();
    session.close(cx);
}

fn paired_sessions(cx: &mut TestAppContext, page: Page) -> (Session, Session) {
    let sender = Session::open(cx, Page::Home);
    let receiver = Session::open(cx, page);
    let a = sender.slot.get().unwrap();
    let b = receiver.slot.get().unwrap();
    let target = b.snapshot().local_id;
    a.discover_local(b).unwrap();
    wait_for(a, |s| s.nearby.contains(&target));
    a.pairing(PairingAction::Start(target)).unwrap();
    let pairing = wait_for(b, |s| s.pairing.is_some());
    b.pairing(PairingAction::Accept(pairing.prompt().unwrap()))
        .unwrap();
    wait_for(a, |s| s.paired_count == 1);
    let window = receiver.window;
    window.update(cx, |_, w, _| w.activate_window()).unwrap();
    cx.run_until_parked();
    (sender, receiver)
}

fn display(
    cx: &mut TestAppContext,
    receiver: &Session,
    snapshot: std::sync::Arc<synra_host::Snapshot>,
) {
    let window = receiver.window;
    window
        .update(cx, |v, _, cx| v.apply_snapshot(snapshot, cx))
        .unwrap();
    gpui::AnyWindowHandle::from(window)
        .update(cx, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn defer_from_settings_restores_the_draft_and_its_focus(cx: &mut TestAppContext) {
    use crate::model::search::{Section, Target};
    use gpui::{EntityInputHandler, Focusable};
    use synra_host::TransferAction;

    let (sender, receiver) = paired_sessions(cx, Page::Settings);
    let window = receiver.window;
    let b = receiver.slot.get().unwrap();
    let target = b.snapshot().local_id;
    let field = window
        .update(cx, |view, w, cx| {
            view.follow_target(Target::Setting(Section::Name), w, cx);
            let field = view.settings.editor.as_ref().unwrap().field.clone();
            field.update(cx, |f, cx| f.replace_text_in_range(None, "Desk", w, cx));
            field.read(cx).focus_handle(cx).focus(w, cx);
            field
        })
        .unwrap();
    cx.run_until_parked();
    let path = sender.temp.path().join("test.txt");
    fs::write(&path, "attachment").unwrap();
    let slot = sender.slot.clone();
    let send = std::thread::spawn(move || slot.get().unwrap().send_loopback_fixture(target, &path));
    let snapshot = wait_for(b, |s| {
        s.transfers
            .iter()
            .any(|r| r.status == TransferState::Pending)
    });
    let id = snapshot.prompt().unwrap();
    display(cx, &receiver, snapshot);
    window
        .update(cx, |view, w, _| {
            assert!(
                view.live.incoming.is_some(),
                "active={} visible={}",
                w.is_window_active(),
                w.visibility().is_visible()
            );
        })
        .unwrap();
    cx.simulate_keystrokes(window.into(), "ctrl-1 escape");
    cx.run_until_parked();
    display(cx, &receiver, wait_for(b, |s| s.prompt().is_none()));
    window
        .update(cx, |v, w, cx| {
            assert_eq!(v.page, Page::Settings);
            assert!(v.live.incoming.is_none());
            assert_eq!(field.read(cx).valid_text(), Some("Desk"));
            assert!(field.read(cx).focus_handle(cx).is_focused(w));
        })
        .unwrap();
    b.transfer(TransferAction::Decline(id)).unwrap();
    assert!(send.join().unwrap().is_err());
    receiver.close(cx);
    sender.close(cx);
}

#[gpui::test]
fn keyboard_decisions_preserve_the_active_page(cx: &mut TestAppContext) {
    let (sender, receiver) = paired_sessions(cx, Page::Home);
    let window = receiver.window;
    let host = receiver.slot.get().unwrap();
    let target = host.snapshot().local_id;
    for (page, accept) in [
        (Page::Home, true),
        (Page::Devices, false),
        (Page::Plugins, true),
    ] {
        window
            .update(cx, |view, w, cx| view.navigate(page, w, cx))
            .unwrap();
        let path = sender.temp.path().join("sample.synra");
        fs::write(&path, b"file only").unwrap();
        let slot = sender.slot.clone();
        let send =
            std::thread::spawn(move || slot.get().unwrap().send_loopback_fixture(target, &path));
        let snapshot = wait_for(host, |s| s.prompt().is_some());
        let id = snapshot.prompt().unwrap();
        display(cx, &receiver, snapshot);
        let handle = gpui::AnyWindowHandle::from(window);
        for _ in 0..if accept { 3 } else { 2 } {
            handle
                .update(cx, |_, w, cx| crate::smoke::press_key(w, cx, "tab"))
                .unwrap();
            cx.run_until_parked();
        }
        handle
            .update(cx, |_, w, cx| crate::smoke::press_key(w, cx, "enter"))
            .unwrap();
        cx.run_until_parked();
        let expected = if accept {
            TransferState::Received
        } else {
            TransferState::Declined
        };
        let done = wait_for(host, |s| {
            s.transfers
                .iter()
                .any(|r| r.id == id && r.status == expected)
        });
        display(cx, &receiver, done);
        assert_eq!(send.join().unwrap().is_ok(), accept);
        window
            .read_with(cx, |view, _| {
                assert_eq!(view.page, page);
                assert!(view.live.incoming.is_none());
            })
            .unwrap();
    }
    receiver.close(cx);
    sender.close(cx);
}
