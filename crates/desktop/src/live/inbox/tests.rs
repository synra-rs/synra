use super::*;
use crate::live::test_session::Session;
use gpui::TestAppContext;
use std::fs;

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
