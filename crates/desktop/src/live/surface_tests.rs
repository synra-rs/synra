//! Delayed clicks from an old detail pane must not replace a live guest.
use super::test_session::Session;
use crate::{model::search::Target, workspace::Page};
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
    let host = session.slot.get().unwrap();
    let manage = |action| host.manage_plugin(action).unwrap();
    manage(PluginAction::Review(package));
    let request = poll(|| {
        host.snapshot()
            .plugins
            .review
            .as_ref()
            .map(|review| review.request)
    });
    manage(PluginAction::Install(request));
    let card = |snapshot: &Snapshot| snapshot.plugins.installed.first().cloned();
    let first = poll(|| card(&host.snapshot()));
    let grants = first.capabilities.into_iter().map(|c| c.name).collect();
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
    let package = synra_host::view_fixture(session.temp.path(), &wasm).unwrap();
    let key = install(&session, package, cx);
    let window = session.window;
    // The real plugin worker must not wake GPUI's single-thread test scheduler.
    // Receive its publication here and hand it to the same workspace as a user click.
    let host = session.slot.get().unwrap();
    let mut guest = futures_lite::future::block_on(host.open_plugin_page(key.clone())).unwrap();
    let click = guest.session().unwrap().activation(4).unwrap();
    let update = futures_lite::future::block_on(guest.activate(&click).unwrap());
    guest.apply(update).unwrap();
    window
        .update(cx, |view, w, cx| {
            view.plugins.surface = Some(guest);
            let page = view.plugins.surface.as_ref().unwrap().session().unwrap();
            let click = page.activation(4).unwrap();
            assert_eq!(
                page.view().unwrap().component(3),
                Some(&synra_host::view::Component::Status("已点击 1 次".into()))
            );
            view.open_surface(key.clone(), w, cx);
            assert!(!view.plugins.busy());
            assert!(
                view.plugins
                    .surface
                    .as_ref()
                    .unwrap()
                    .session()
                    .unwrap()
                    .accepts(&click)
            );
            view.plugins.clear_draft();
            // Two rapid opens followed by navigation, before GPUI polls the request.
            view.open_surface(key.clone(), w, cx);
            view.open_surface(key.clone(), w, cx);
            assert!(view.plugins.busy());
            view.navigate(Page::Home, w, cx);
            view.open_surface(key, w, cx);
            assert!(!view.plugins.busy());
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, _| {
            assert!(view.plugins.surface.is_none() && !view.plugins.busy());
        })
        .unwrap();
    session.close(cx);
}
