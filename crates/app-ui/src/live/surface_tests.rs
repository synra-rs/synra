//! Delayed clicks from an old detail pane must not replace a live guest.
#[cfg(windows)]
mod approval;

#[cfg(windows)]
#[gpui::test]
#[ignore = "requires scripts/hotkey.ps1"]
fn shortcut_review(cx: &mut TestAppContext) {
    approval::exercise(cx, synra_host::ReviewAction::SimulateKeys);
}

mod lifecycle;
mod packages;
mod updates;

use super::test_session::Session;
use crate::{Workspace, guest::Reservation, model::search::Target, workspace::Page};
use gpui::TestAppContext;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use synra_host::{PluginAction, PluginKey, Snapshot};

fn poll<T>(mut read: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for plugin");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn install(session: &Session, package: PathBuf, cx: &mut TestAppContext) -> PluginKey {
    install_with(session, package, cx, |_| true)
}

fn install_with(
    session: &Session,
    package: PathBuf,
    cx: &mut TestAppContext,
    allow: impl Fn(&str) -> bool,
) -> PluginKey {
    let host = session.slot.get().unwrap();
    let manage = |action| host.manage_plugin(action).unwrap();
    manage(PluginAction::Review(package));
    let (request, id) = poll(|| {
        let snapshot = host.snapshot();
        let review = snapshot.plugins.review.as_ref()?;
        Some((review.request, review.id.clone()))
    });
    manage(PluginAction::Install(request));
    let card = |snapshot: &Snapshot| snapshot.plugins.find_by_id(id.as_str()).cloned();
    let first = poll(|| card(&host.snapshot()));
    let grants = first
        .capabilities
        .into_iter()
        .filter(|c| c.kind != synra_host::CapabilityKind::Unavailable && allow(&c.name))
        .map(|c| c.name)
        .collect();
    manage(PluginAction::Consent(first.key, grants));
    let approved = poll(|| card(&host.snapshot()).filter(|p| p.approved));
    manage(PluginAction::Enable(approved.key));
    let active = poll(|| card(&host.snapshot()).filter(|p| p.active));
    session
        .window
        .update(cx, |view, w, cx| {
            let snapshot = host.snapshot();
            view.follow_installed(&snapshot.plugins);
            view.live.snapshot = Some(snapshot);
            view.follow_target(Target::Plugin(active.key.clone()), w, cx);
        })
        .unwrap();
    cx.run_until_parked();
    active.key
}

#[gpui::test]
fn headless_plugins_never_reserve_a_window_or_open_request(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let package =
        synra_host::plugin_fixture(session.temp.path(), "@acme/headless", "1.0.0", &[]).unwrap();
    let key = install(&session, package, cx);
    session
        .window
        .update(cx, |view, w, cx| {
            view.open_surface(key, w, cx);
            assert!(!view.plugins.busy());
            assert!(view.plugins.surface.is_none() && view.plugins.error.is_none());
        })
        .unwrap();
    session.close(cx);
}

#[gpui::test]
#[ignore = "requires the SDK component from scripts/roundtrip.ps1 -GuestOnly"]
fn duplicate_open_preserves_the_current_wasm_publication(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Plugins);
    let wasm = PathBuf::from(std::env::var_os("SYNRA_ROUNDTRIP_WASM").expect("fixture path"));
    let package = synra_host::view_fixture(session.temp.path(), &wasm, "@acme/roundtrip").unwrap();
    let key = install(&session, package, cx);
    let window = session.window;
    // The real plugin worker must not wake GPUI's single-thread test scheduler.
    // Prepare the first publication synchronously. Open the real window root afterwards.
    let host = session.slot.get().unwrap();
    let mut guest = futures_lite::future::block_on(host.open_plugin_page(key.clone())).unwrap();
    let click = guest.session().unwrap().activation(4).unwrap();
    let update = futures_lite::future::block_on(guest.activate(&click).unwrap());
    guest.apply(update).unwrap();
    let epoch = host.snapshot().epoch;
    let source = window.read_with(cx, |view, _| view.source.clone()).unwrap();
    let ticket = cx.update(|cx| {
        crate::guest::track_closures(cx);
        let ticket = Reservation::acquire(epoch, &key, cx).unwrap();
        assert!(Reservation::acquire(epoch, &key, cx).is_none());
        ticket
    });
    let retained = ticket.clone();
    let plugin = cx.add_window(|w, cx| Workspace::new_guest(source, ticket, guest, w, cx));
    let click = plugin
        .read_with(cx, |view, _| {
            let page = view.plugins.surface.as_ref().unwrap().session().unwrap();
            assert_eq!(
                page.view().unwrap().component(3),
                Some(&synra_host::view::Component::Status("已点击 1 次".into()))
            );
            page.activation(4).unwrap()
        })
        .unwrap();
    window
        .update(cx, |view, w, cx| {
            view.open_surface(key.clone(), w, cx);
            assert!(!view.plugins.busy() && view.plugins.surface.is_none());
        })
        .unwrap();
    plugin
        .update(cx, |view, w, _| {
            let page = view.plugins.surface.as_ref().unwrap().session().unwrap();
            assert!(page.accepts(&click));
            w.remove_window();
        })
        .unwrap();
    cx.run_until_parked();
    // A delayed observer still holds the old ticket. Closure must release the slot anyway.
    assert_eq!(retained.window().unwrap().window_id(), plugin.window_id());
    window
        .update(cx, |view, w, cx| {
            // Two rapid opens followed by navigation, before GPUI polls the request.
            view.open_surface(key.clone(), w, cx);
            view.open_surface(key.clone(), w, cx);
            assert!(view.plugins.busy());
            view.navigate(Page::Home, w, cx);
            view.open_surface(key.clone(), w, cx);
            assert!(!view.plugins.busy());
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert!(Reservation::acquire(epoch, &key, cx).is_some());
            assert!(view.plugins.surface.is_none() && !view.plugins.busy());
        })
        .unwrap();
    session.close(cx);
}
