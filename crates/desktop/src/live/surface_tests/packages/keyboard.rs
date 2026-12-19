//! Scrolling an installation review must not approve a package or any permission.
use super::*;
use gpui::{ScrollHandle, px, size};

fn draw(s: &Session, visual: &mut VisualTestContext, cx: &mut TestAppContext) -> ScrollHandle {
    visual.update(|w, cx| w.draw(cx).clear(cx));
    s.window
        .read_with(cx, |v, _| v.plugins.scroll.clone())
        .unwrap()
}

#[gpui::test]
fn page_through_review_then_tab_through_permissions(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    visual.simulate_resize(size(px(860.), px(620.)));
    let caps = [
        "device:list",
        "storage:local:read",
        "storage:local:write",
        "event:subscribe:_synra.device.changed",
        "device:send:11111111-1111-4111-8111-111111111111",
        "device:send:22222222-2222-4222-8222-222222222222",
        "device:send:33333333-3333-4333-8333-333333333333",
        "file:transfer:send",
        "file:transfer:read",
        "device:send:*",
    ];
    let package = synra_host::plugin_fixture(s.temp.path(), ID, "1.0.0", &caps).unwrap();
    command(&s, cx, Review(package));
    publish(&s, cx, |lib| lib.review.is_some());
    s.window.update(cx, |v, w, cx| v.focus_page(w, cx)).unwrap();
    let review = draw(&s, &mut visual, cx);
    assert!(review.max_offset().y > px(0.));
    for key in ["pagedown", "pageup", "end", "home", "end"] {
        visual.simulate_keystrokes(key);
        draw(&s, &mut visual, cx);
        match key {
            "pagedown" => assert!(review.offset().y < px(0.)),
            "end" => assert_eq!(review.offset().y, -review.max_offset().y),
            _ => assert_eq!(review.offset().y, px(0.)),
        }
    }
    let snapshot = s.slot.get().unwrap().snapshot();
    assert!(snapshot.plugins.installed.is_empty());
    let request = snapshot.plugins.review.as_ref().unwrap().request;
    command(&s, cx, InstallAndEnable(request));
    publish(&s, cx, |lib| lib.find_by_id(ID).is_some_and(|c| c.active));
    let running = card(&s, cx);
    assert!(running.capabilities.iter().all(|cap| cap.granted));
    command(&s, cx, Disable(running.key));
    publish(&s, cx, |lib| lib.find_by_id(ID).is_some_and(|c| !c.enabled));
    s.window
        .update(cx, |v, w, cx| {
            let card = v
                .live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .find_by_id(ID)
                .unwrap();
            v.plugins.draft = Some((card.key.clone(), Default::default()));
            v.focus_page(w, cx);
            cx.notify();
        })
        .unwrap();
    let scroll = draw(&s, &mut visual, cx);
    assert_eq!(scroll.offset().y, px(0.));
    let visible = |visual: &mut VisualTestContext| {
        let row = visual.debug_bounds("permission-device:send:*").unwrap();
        row.top() >= scroll.bounds().top() && row.bottom() <= scroll.bounds().bottom()
    };
    assert!(!visible(&mut visual));
    for _ in 0..32 {
        visual.simulate_keystrokes("tab");
        draw(&s, &mut visual, cx);
        if visible(&mut visual) {
            break;
        }
    }
    assert!(visible(&mut visual));
    s.window
        .read_with(cx, |v, _| {
            assert!(v.plugins.draft.as_ref().unwrap().1.is_empty());
        })
        .unwrap();
    s.close(cx);
}
