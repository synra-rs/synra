//! Exercise the actual window root and Wasm lease without opening OS windows.
use super::*;
use gpui::{AnyWindowHandle, WindowHandle};

type Handle = WindowHandle<Workspace>;

fn mount(session: &Session, key: &PluginKey, cx: &mut TestAppContext) -> Handle {
    let host = session.slot.get().unwrap();
    let source = session
        .window
        .read_with(cx, |v, _| v.source.clone())
        .unwrap();
    let ticket = cx.update(|app| Reservation::acquire(host.snapshot().epoch, key, app).unwrap());
    let page = futures_lite::future::block_on(host.open_plugin_page(key.clone())).unwrap();
    cx.add_window(|w, cx| Workspace::new_guest(source, ticket, page, w, cx))
}

fn open(session: &Session, key: &PluginKey, cx: &mut TestAppContext) -> Handle {
    let window = mount(session, key, cx);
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
fn reload_closes_the_old_window_and_expires_a_pending_decision(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let package = synra_host::view_fixture(session.temp.path(), &wasm, "@acme/roundtrip").unwrap();
    let key = install(&session, package, cx);
    let host = session.slot.get().unwrap();
    let baseline = host.active_snapshot_subscriptions();
    cx.update(crate::guest::track_closures);
    // Queue the host's change before the first poll. The deterministic GPUI
    // scheduler must never receive a wake from an external Wasm worker.
    let old = mount(&session, &key, cx);
    let stale = old
        .read_with(cx, |v, _| {
            v.guest_binding().unwrap().2.activation(4).unwrap()
        })
        .unwrap();
    session
        .window
        .update(cx, |v, _, _| {
            v.plugins.confirm = Some(PluginAction::Reload(key.clone()));
        })
        .unwrap();

    // A second management request wins while the main window is reviewing.
    host.manage_plugin(PluginAction::Reload(key.clone()))
        .unwrap();
    let fresh = poll(|| {
        let snapshot = host.snapshot();
        let card = snapshot.plugins.find_by_id(key.id.as_str())?;
        (card.active && card.key != key).then(|| card.key.clone())
    });
    session
        .window
        .update(cx, |v, _, cx| {
            v.apply_snapshot(host.snapshot(), cx);
            assert!(v.plugins.confirm.is_none());
        })
        .unwrap();
    cx.run_until_parked();
    assert!(old.read_with(cx, |_, _| ()).is_err());
    assert_eq!(host.active_snapshot_subscriptions(), baseline);
    let next = open(&session, &fresh, cx);
    next.update(cx, |v, w, cx| {
        assert!(!v.guest_binding().unwrap().2.accepts(&stale));
        v.close_guest(w, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(host.active_snapshot_subscriptions(), baseline);
    session.close(cx);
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

#[gpui::test]
#[ignore = "requires the SDK component from scripts/roundtrip.ps1 -GuestOnly"]
fn desktop_navigation_returns_to_the_same_guest(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let package = synra_host::navigation_fixture(session.temp.path(), &wasm).unwrap();
    let key = install(&session, package, cx);
    cx.update(crate::guest::track_closures);
    let window = open(&session, &key, cx);
    let first = window
        .read_with(cx, |v, _| {
            let (_, card, surface) = v.guest_binding().unwrap();
            assert_eq!(card.navigation.home.as_ref().unwrap().title, "Counter");
            assert_eq!(card.navigation.position, Some(0));
            assert_eq!(card.navigation.toolbar.as_ref().unwrap().title, "Files");
            surface.activation(60).unwrap()
        })
        .unwrap();
    for (press, visible) in [(60, 61), (61, 60)] {
        window
            .update(cx, |v, _, _| {
                let page = v.plugins.surface.as_mut().unwrap();
                let action = page.session().unwrap().activation(press).unwrap();
                let change = futures_lite::future::block_on(page.activate(&action).unwrap());
                page.apply(change).unwrap();
                let current = page.session().unwrap();
                assert!(!current.accepts(&first));
                assert!(current.activation(visible).is_some());
                assert!(current.activation(press).is_none());
            })
            .unwrap();
        draw(window, cx);
    }
    window.update(cx, |v, w, cx| v.close_guest(w, cx)).unwrap();
    cx.run_until_parked();
    session.close(cx);
}

#[gpui::test]
#[ignore = "requires the SDK component from scripts/roundtrip.ps1 -GuestOnly"]
fn inline_guest_returns_to_the_same_host_on_close_or_revocation(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let package = synra_host::view_fixture(session.temp.path(), &wasm, "@acme/roundtrip").unwrap();
    let key = install(&session, package, cx);
    let host = session.slot.get().unwrap();
    let baseline = host.active_snapshot_subscriptions();
    let visual = gpui::VisualTestContext::from_window(session.window.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(368.), gpui::px(720.)));
    for revoke in [false, true] {
        let page = futures_lite::future::block_on(host.open_plugin_page(key.clone())).unwrap();
        session
            .window
            .update(cx, |v, w, cx| {
                let ticket = Reservation::acquire(host.snapshot().epoch, &key, cx).unwrap();
                v.embed_guest(ticket, page, w, cx);
            })
            .unwrap();
        draw(session.window, cx);
        assert_eq!(cx.read(|app| app.windows().len()), 1);
        assert_eq!(host.active_snapshot_subscriptions(), baseline + 1);
        session
            .window
            .update(cx, |v, w, cx| {
                let guest = v.embedded.as_ref().unwrap();
                guest.update(cx, |child, cx| {
                    assert!(child.guest_binding().is_some());
                    if revoke {
                        child.retire_guest(cx);
                    } else {
                        child.close_guest(w, cx);
                    }
                });
            })
            .unwrap();
        draw(session.window, cx);
        session
            .window
            .update(cx, |v, w, _| {
                assert!(v.embedded.is_none());
                assert!(v.plugin_focus.is_focused(w));
                assert_eq!(v.page, Page::Plugins);
            })
            .unwrap();
        assert_eq!(host.active_snapshot_subscriptions(), baseline);
    }
    session.close(cx);
}
