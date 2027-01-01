//! Test real workspace ownership with GPUI's deterministic test dispatcher.
//! The ignored negative control requires gpui/leak-detection; it must fail
//! when the dependency silently uses the no-op detector.
#[cfg(windows)]
mod accessibility;
mod actions;
mod button;
mod controls;
mod feedback;
mod menu;

use super::*;
use gpui::TestAppContext;
use synra_host::Catalog;

struct HeldForDetection;

#[gpui::test]
#[ignore = "requires gpui/leak-detection"]
fn retained_handle_must_be_reported(cx: &mut TestAppContext) {
    let baseline = cx.read(|app| app.leak_detector_snapshot());
    let held = cx.new(|_| HeldForDetection);
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cx.read(|app| app.assert_no_new_leaks(&baseline));
    }));
    drop(held);
    cx.run_until_parked();
    let payload = failure.expect_err("GPUI leak detection is disabled");
    let message = payload.downcast_ref::<String>().expect("GPUI panic text");
    assert!(message.contains("New entity leaks detected since snapshot:"));
    assert!(message.contains("HeldForDetection"), "{message}");
    cx.read(|app| app.assert_no_new_leaks(&baseline));
}

fn open(cx: &mut TestAppContext) -> gpui::WindowHandle<Workspace> {
    let handle =
        cx.add_window(|window, cx| Workspace::new(Source::Local(Catalog::Sample(8)), window, cx));
    cx.run_until_parked();
    handle
        .update(cx, |view, _, _| {
            assert!(!view.loading());
            assert_eq!(view.devices.len(), 8);
        })
        .unwrap();
    handle
}

fn close(handle: gpui::WindowHandle<Workspace>, cx: &mut TestAppContext) {
    handle
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(cx.read(|app| app.windows().is_empty()));
}

#[gpui::test]
fn closing_a_window_releases_the_query_and_its_field(cx: &mut TestAppContext) {
    close(open(cx), cx);
    let baseline = cx.read(|app| app.leak_detector_snapshot());
    for pass in 0..5 {
        let window = open(cx);
        let cancel = Arc::new(AtomicBool::new(false));
        let (started, ready) = async_channel::bounded(1);
        let (finish, blocked) = async_channel::bounded(1);
        let (view, field) = window
            .update(cx, |view, _, cx| {
                let worker = cx.background_executor().spawn(async move {
                    started.send(()).await.unwrap();
                    blocked.recv().await.unwrap()
                });
                view.await_devices(cancel.clone(), worker, cx);
                (cx.weak_entity(), view.field.downgrade())
            })
            .unwrap();
        cx.run_until_parked();
        ready.try_recv().expect("worker did not start");
        assert!(!cancel.load(Ordering::Relaxed));
        assert!(!finish.is_closed());

        close(window, cx);
        assert!(cancel.load(Ordering::Relaxed));
        assert!(view.upgrade().is_none());
        assert!(field.upgrade().is_none());
        let late = if pass % 2 == 0 {
            Ok(Vec::new())
        } else {
            Err(anyhow::anyhow!("late read error"))
        };
        assert!(matches!(
            finish.try_send(late),
            Err(async_channel::TrySendError::Closed(_))
        ));
        assert_eq!(Arc::strong_count(&cancel), 1);
        cx.read(|app| app.assert_no_new_leaks(&baseline));
    }
}
