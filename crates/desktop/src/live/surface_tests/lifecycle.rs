//! Exercise the actual window root and Wasm lease without opening OS windows.
use super::*;
use gpui::{AnyWindowHandle, WindowHandle};

type Handle = WindowHandle<Workspace>;

fn open(session: &Session, key: &PluginKey, cx: &mut TestAppContext) -> Handle {
    let host = session.slot.get().unwrap();
    let source = session
        .window
        .read_with(cx, |v, _| v.source.clone())
        .unwrap();
    let ticket = cx.update(|app| Reservation::acquire(host.snapshot().epoch, key, app).unwrap());
    let page = futures_lite::future::block_on(host.open_plugin_page(key.clone())).unwrap();
    let window = cx.add_window(|w, cx| Workspace::new_guest(source, ticket, page, w, cx));
    draw(window, cx);
    assert!(
        window
            .read_with(cx, |v, _| v.guest_binding().is_some())
            .unwrap()
    );
    window
}

fn draw(window: Handle, cx: &mut TestAppContext) {
    AnyWindowHandle::from(window)
        .update(cx, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui::test]
#[ignore = "requires the SDK component from scripts/roundtrip.ps1 -GuestOnly"]
fn closing_fifty_windows_preserves_an_independent_guest_and_releases_every_lease(
    cx: &mut TestAppContext,
) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let mut install_as = |id| {
        let package = synra_host::view_fixture(session.temp.path(), &wasm, id).unwrap();
        install(&session, package, cx)
    };
    let main = install_as("@acme/roundtrip");
    let other = install_as("@acme/second");
    let host = session.slot.get().unwrap();
    let baseline = host.active_snapshot_subscriptions();
    cx.update(crate::guest::track_closures);
    let independent = open(&session, &other, cx);
    let retained = independent
        .read_with(cx, |v, _| {
            v.guest_binding().unwrap().2.activation(4).unwrap()
        })
        .unwrap();
    let leaks = cx.read(|app| app.leak_detector_snapshot());

    for pass in 0..50 {
        let window = open(&session, &main, cx);
        assert_eq!(host.active_snapshot_subscriptions(), baseline + 2);
        let root = window
            .update(cx, |_, w, cx| {
                // Refresh, close, then the live guest button.
                for _ in 0..3 {
                    w.focus_next(cx);
                }
                cx.weak_entity()
            })
            .unwrap();
        draw(window, cx);
        let button = window
            .update(cx, |v, w, cx| {
                assert!(!v.plugin_focus.is_focused(w));
                let button = w.focused(cx).unwrap().downgrade();
                if pass % 2 == 0 {
                    v.close_guest(w, cx);
                } else {
                    w.remove_window();
                }
                button
            })
            .unwrap();
        cx.run_until_parked();
        assert!(root.upgrade().is_none());
        assert!(button.upgrade().is_none());
        assert_eq!(host.active_snapshot_subscriptions(), baseline + 1);
        cx.read(|app| {
            assert_eq!(app.windows().len(), 2);
            assert_eq!(
                crate::guest::only_guest(app).unwrap().window_id(),
                independent.window_id()
            );
            app.assert_no_new_leaks(&leaks);
        });
        assert!(
            independent
                .read_with(cx, |v, _| v.guest_binding().unwrap().2.accepts(&retained))
                .unwrap()
        );
    }
    independent
        .update(cx, |v, w, cx| v.close_guest(w, cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(host.active_snapshot_subscriptions(), baseline);
    assert!(cx.read(|app| crate::guest::only_guest(app).is_none()));
    session.close(cx);
}
