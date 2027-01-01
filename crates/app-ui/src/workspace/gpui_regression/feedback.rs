use super::*;
use gpui::VisualTestContext;

#[gpui::test]
fn long_errors_and_activity_leave_the_device_browser_in_place(cx: &mut TestAppContext) {
    let window = open(cx);
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    let draw = |ui: &mut VisualTestContext| {
        ui.run_until_parked();
        ui.update(|w, cx| w.draw(cx).clear(cx));
        ui.debug_bounds("device-browser").unwrap()
    };
    let browser = draw(&mut ui);
    assert!(ui.debug_bounds("feedback-button").is_none());
    window
        .update(&mut ui, |view, _, cx| {
            view.error = Some("连接中断 Connection lost ".repeat(40));
            cx.notify();
        })
        .unwrap();
    assert_eq!(browser, draw(&mut ui));
    let trigger = ui.debug_bounds("feedback-button").unwrap();
    ui.simulate_click(trigger.center(), Default::default());
    assert_eq!(browser, draw(&mut ui));
    assert!(ui.debug_bounds("activity").is_some());
    window
        .update(&mut ui, |view, _, cx| {
            view.error = None;
            cx.notify();
        })
        .unwrap();
    assert_eq!(browser, draw(&mut ui));
    assert!(ui.debug_bounds("activity").is_none());
    close(window, cx);
}

#[gpui::test]
fn short_windows_keep_activity_and_escape_closes_only_one_layer(cx: &mut TestAppContext) {
    use crate::live::test_session::Session;
    use gpui::{px, size};
    let session = Session::open(cx, Page::Settings);
    let window = session.window;
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    for (width, height) in [(780., 305.), (980., 650.), (365., 720.)] {
        ui.simulate_resize(size(px(width), px(height)));
        window
            .update(&mut ui, |v, w, cx| {
                v.navigate(Page::Settings, w, cx);
                v.settings.error = Some("Connection failed".into());
                cx.notify();
            })
            .unwrap();
        ui.run_until_parked();
        ui.update(|w, cx| w.draw(cx).clear(cx));
        let toggle = ui.debug_bounds("feedback-button").unwrap();
        assert!(toggle.bottom() <= px(height));
        ui.simulate_click(toggle.center(), Default::default());
        ui.run_until_parked();
        ui.update(|w, cx| w.draw(cx).clear(cx));
        assert!(ui.debug_bounds("activity").is_some());
        ui.simulate_keystrokes("escape");
        window
            .update(&mut ui, |v, _, _| {
                assert!(!v.activity_open.get());
                assert_eq!(v.page, Page::Settings);
            })
            .unwrap();
        ui.simulate_keystrokes("escape");
        window
            .update(&mut ui, |v, _, _| assert_eq!(v.page, Page::Home))
            .unwrap();
    }
    session.close(cx);
}

#[gpui::test]
fn link_and_text_use_one_queue_and_keep_the_browser_still(cx: &mut TestAppContext) {
    use crate::{
        handoff::{self, Intent, Links},
        live::test_session::Session,
        opening::Target,
    };
    let session = Session::open(cx, Page::Devices);
    let mut ui = VisualTestContext::from_window(session.window.into(), cx);
    let (sender, receiver) = handoff::channel();
    let draw = |ui: &mut VisualTestContext| {
        ui.run_until_parked();
        ui.update(|w, cx| w.draw(cx).clear(cx));
        ui.debug_bounds("device-browser").unwrap()
    };
    let original = draw(&mut ui);
    ui.update(|_, cx| {
        cx.set_global(Links(session.slot.opens.clone()));
        handoff::listen(cx, &receiver);
    });
    assert!(sender.send(vec![
        Intent::Text("sample".into()),
        Intent::Link("synra://share?url=sample".into()),
        Intent::Link("synra://device?id=abcdef01-2345-4678-9abc-123456789abc".into())
    ]));
    assert_eq!(draw(&mut ui), original);
    let first = session.slot.opens.peek().unwrap();
    assert!(matches!(first.target, Target::Share(_)));
    session
        .window
        .update(&mut ui, |v, _, cx| v.toggle_share(first.id, cx))
        .unwrap();
    assert_eq!(draw(&mut ui), original);
    ui.simulate_keystrokes("escape");
    session
        .window
        .update(&mut ui, |v, w, cx| {
            assert!(v.expanded_share.is_none());
            assert_eq!(v.page, Page::Devices);
            v.resolve_open(first.id, false, w, cx);
            assert!(v.take_visible_share(first.id, cx).is_none());
        })
        .unwrap();
    assert!(matches!(
        session.slot.opens.peek().unwrap().target,
        Target::Device(_)
    ));
    drop(sender);
    session.close(cx);
}
