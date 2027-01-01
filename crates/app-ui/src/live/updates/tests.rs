use super::*;
use std::{cell::Cell, pin::pin, task::Poll};
use synra_host::{Host, HostConfig, Network};

fn initial() -> Arc<Snapshot> {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::start(HostConfig {
        directory: dir.path().to_owned(),
        display_name: None,
        network: Network::Loopback,
    })
    .unwrap();
    host.snapshot()
}

fn advance(snapshot: &Snapshot, by: u64) -> Arc<Snapshot> {
    let mut next = snapshot.clone();
    next.revision += by;
    Arc::new(next)
}

#[gpui::test]
fn continuous_refills_yield_to_input_and_wake_the_tail(app: &mut gpui::TestAppContext) {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        task::{Context, Wake, Waker},
    };
    use synra_host::Catalog;

    struct Signal(AtomicBool);
    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let signal = Arc::new(Signal(AtomicBool::new(false)));
    let waker = Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let (tx, rx) = async_channel::bounded(1);
    let start = initial();
    let window =
        app.add_window(|window, cx| Workspace::new(Source::Local(Catalog::Sample(2)), window, cx));
    app.run_until_parked();
    window
        .update(app, |view, w, cx| {
            view.live.snapshot = Some(start.clone());
            view.list_focus.focus(w, cx);
        })
        .unwrap();
    app.run_until_parked();
    let mut foreground = app.to_async();
    tx.try_send(start.clone()).unwrap();
    let count = Cell::new(0);
    let mut task = pin!(receive(rx, |snapshot| {
        let pass = count.get();
        assert_eq!(snapshot.revision, start.revision + 2 * pass);
        window
            .update(&mut foreground, |view, _, cx| {
                view.apply_snapshot(snapshot.clone(), cx);
            })
            .unwrap();
        count.set(pass + 1);
        if pass < 255 {
            tx.try_send(advance(&snapshot, 1)).unwrap();
            tx.force_send(advance(&snapshot, 2)).unwrap();
        }
        true
    }));
    for pass in 1..=256 {
        assert_eq!(task.as_mut().poll(&mut cx), Poll::Pending);
        assert_eq!(count.get(), pass);
        if pass == 128 {
            app.simulate_keystrokes(window.into(), "down");
            window
                .update(app, |view, _, _| {
                    assert_eq!(view.devices.position(), Some(1));
                    assert_eq!(
                        view.live.snapshot.as_ref().unwrap().revision,
                        start.revision + 254
                    );
                })
                .unwrap();
        }
        assert!(signal.0.swap(false, Ordering::Relaxed));
    }
    assert_eq!(task.as_mut().poll(&mut cx), Poll::Pending);
    assert!(!signal.0.load(Ordering::Relaxed));
    tx.close();
    assert_eq!(task.as_mut().poll(&mut cx), Poll::Ready(()));
    window
        .update(app, |view, w, _| {
            assert_eq!(view.devices.position(), Some(1));
            assert_eq!(
                view.live.snapshot.as_ref().unwrap().revision,
                start.revision + 510
            );
            w.remove_window();
        })
        .unwrap();
    app.run_until_parked();
}

#[gpui::test]
fn device_read_failure_returns_modal_focus_without_reviving_a_decision(
    cx: &mut gpui::TestAppContext,
) {
    use crate::workspace::device::Change;
    use gpui::Focusable;
    use synra_host::{Catalog, diagnostics::Event};

    for recover_before_draw in [false, true] {
        let window = cx
            .add_window(|window, cx| Workspace::new(Source::Local(Catalog::Sample(2)), window, cx));
        cx.run_until_parked();
        let mut snapshot = initial();
        window
            .update(cx, |view, w, cx| {
                let row = view.devices.current().unwrap().clone();
                Arc::make_mut(&mut snapshot).devices = vec![row.clone()].into();
                view.live.snapshot = Some(snapshot.clone());
                view.review_device(row.device_id, Change::Forget, w, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |view, w, cx| {
                assert!(view.live.confirm.as_ref().unwrap().cancel.is_focused(w));
                let mut unavailable = (*snapshot).clone();
                unavailable.notice = Some(Event::DeviceRead);
                unavailable.devices = Arc::default();
                view.follow_devices(&unavailable);
                view.live.snapshot = Some(Arc::new(unavailable));
                if recover_before_draw {
                    view.follow_devices(&snapshot);
                    view.live.snapshot = Some(snapshot.clone());
                }
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |view, w, cx| {
                assert!(view.live.confirm.is_none());
                if recover_before_draw {
                    assert!(view.list_focus.is_focused(w));
                } else {
                    assert!(view.field.focus_handle(cx).is_focused(w));
                }
                w.remove_window();
            })
            .unwrap();
        cx.run_until_parked();
    }
}

#[cfg(windows)]
#[gpui::test]
fn hidden_home_keeps_the_latest_state_and_refreshes_once_on_resume(cx: &mut gpui::TestAppContext) {
    use crate::workspace::Page;
    use std::rc::Rc;
    use synra_host::Catalog;

    let window =
        cx.add_window(|window, cx| Workspace::new(Source::Local(Catalog::Sample(2)), window, cx));
    cx.run_until_parked();
    let start = initial();
    let last = advance(&start, 512);
    let notifications = Rc::new(Cell::new(0));
    let _observer = window
        .update(cx, |view, _, cx| {
            view.page = Page::Home;
            view.live.snapshot = Some(start.clone());
            view.set_host_visible(false, cx);
            let n = notifications.clone();
            cx.observe_self(move |_, _| n.set(n.get() + 1))
        })
        .unwrap();
    cx.run_until_parked();
    notifications.set(0);
    window
        .update(cx, |view, _, cx| {
            view.apply_snapshot(last.clone(), cx);
            view.apply_snapshot(start.clone(), cx);
            let mut unrelated = (*last).clone();
            unrelated.epoch = synra_host::RequestId::new();
            unrelated.revision += 1;
            view.apply_snapshot(Arc::new(unrelated), cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 0);
    window
        .update(cx, |view, _, cx| {
            assert!(Arc::ptr_eq(view.live.snapshot.as_ref().unwrap(), &last));
            view.set_host_visible(true, cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 1);
    window.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
}
