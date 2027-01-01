//! Hold actual page replies at the foreground boundary. No timer sleeps,
//! networking, or changes to the production refresh interval are required.
use super::*;
use futures_lite::future::{block_on, poll_once};
use std::{
    cell::{Cell, RefCell},
    future::ready,
    pin::pin,
};

#[gpui::test]
#[ignore = "requires the SDK component from scripts/roundtrip.ps1 -GuestOnly"]
fn changes_during_a_read_collapse_to_one_followup_and_close_wins(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let package = synra_host::view_fixture(session.temp.path(), &wasm, "@acme/roundtrip").unwrap();
    let key = install(&session, package, cx);
    let host = session.slot.get().unwrap();
    let mut page = block_on(host.open_plugin_page(key.clone())).unwrap();
    let changes = page.take_changes().unwrap();
    let page = RefCell::new(page);
    let reads = Cell::new(0);
    let replies = Cell::new(0);
    let (release, held) = async_channel::bounded(1);
    let mut follow = pin!(crate::renderer::observe(
        &changes,
        || ready(()),
        || {
            reads.set(reads.get() + 1);
            let result = block_on(page.borrow().observe().unwrap());
            let held = held.clone();
            Some(async move {
                held.recv().await.unwrap();
                result
            })
        },
        |update| {
            replies.set(replies.get() + 1);
            // The first read is superseded by the click. The next one
            // matches the already published latest counter.
            assert!(!page.borrow_mut().apply_change(update).unwrap());
        }
    ));
    page.borrow().request_refresh();
    assert!(block_on(poll_once(follow.as_mut())).is_none());
    assert_eq!(reads.get(), 1);
    {
        let mut page = page.borrow_mut();
        let click = page.session().unwrap().activation(4).unwrap();
        let result = block_on(page.activate(&click).unwrap());
        page.apply(result).unwrap();
    }
    for _ in 0..3 {
        page.borrow().request_refresh();
        assert!(block_on(poll_once(follow.as_mut())).is_none());
        assert_eq!((reads.get(), replies.get()), (1, 0));
    }
    release.try_send(()).unwrap();
    assert!(block_on(poll_once(follow.as_mut())).is_none());
    assert_eq!((reads.get(), replies.get()), (2, 1));
    release.try_send(()).unwrap();
    assert!(block_on(poll_once(follow.as_mut())).is_none());
    assert_eq!((reads.get(), replies.get()), (2, 2));
    assert_eq!(
        page.borrow()
            .session()
            .unwrap()
            .view()
            .unwrap()
            .component(3),
        Some(&synra_host::view::Component::Status("已点击 1 次".into()))
    );

    page.borrow().request_refresh();
    assert!(block_on(poll_once(follow.as_mut())).is_none());
    page.borrow().request_refresh();
    host.manage_plugin(PluginAction::Revoke(key)).unwrap();
    release.try_send(()).unwrap();
    assert!(block_on(poll_once(follow.as_mut())).is_some());
    assert_eq!((reads.get(), replies.get()), (3, 2));
    assert!(page.borrow().session().is_none());
    session.close(cx);
}
