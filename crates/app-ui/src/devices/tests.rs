use super::*;
use gpui::{TestAppContext, VisualTestContext, size};

fn frame(ui: &mut VisualTestContext) -> String {
    ui.run_until_parked();
    ui.update(|w, cx| {
        w.draw(cx).clear(cx);
        w.debug_a11y_tree_json().unwrap()
    })
}

fn open_clear(ui: &mut VisualTestContext) {
    let trigger = ui.debug_bounds("more-actions").unwrap();
    ui.simulate_click(trigger.center(), Default::default());
    frame(ui);
    let menu = ui.debug_bounds("action-panel").unwrap();
    ui.simulate_click(menu.center(), Default::default());
    assert!(frame(ui).contains("共 7 条曾见记录"));
}

#[gpui::test]
fn one_device_page_supports_narrow_and_wide_confirmation(cx: &mut TestAppContext) {
    for width in [340., 920.] {
        let window = cx.add_window(|w, cx| DevicePage::new(None, w, cx));
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        ui.simulate_accessibility_activation();
        ui.simulate_resize(size(px(width), px(680.)));
        assert!(frame(&mut ui).contains("更多设备操作"));
        let trigger = ui.debug_bounds("more-actions").unwrap();
        assert!(trigger.right() <= px(width));
        open_clear(&mut ui);
        ui.simulate_keystrokes("escape");
        assert!(!frame(&mut ui).contains("确认清空"));
        open_clear(&mut ui);
        ui.simulate_keystrokes("tab");
        frame(&mut ui);
        window
            .update(&mut ui, |page, w, _| {
                assert!(page.apply.is_focused(w));
            })
            .unwrap();
        ui.update(|w, cx| {
            // GPUI buttons activate on release. Simulated keystrokes send only key-down.
            let keystroke = gpui::Keystroke::parse("enter").unwrap();
            w.dispatch_keystroke(keystroke.clone(), cx);
            w.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                cx,
            );
        });
        frame(&mut ui);
        window
            .update(&mut ui, |page, w, cx| {
                assert_eq!(page.demo.list.total(), 5);
                page.reset(w, cx);
                assert_eq!(page.demo.list.total(), 12);
                w.remove_window();
            })
            .unwrap();
    }
}

#[gpui::test]
fn list_detail_preserves_device_identity_when_resized(cx: &mut TestAppContext) {
    let window = cx.add_window(|w, cx| DevicePage::new(None, w, cx));
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    ui.simulate_accessibility_activation();
    ui.simulate_resize(size(px(390.), px(780.)));
    frame(&mut ui);
    ui.simulate_keystrokes("down enter");
    assert!(frame(&mut ui).contains("返回列表"));
    ui.simulate_resize(size(px(940.), px(700.)));
    let tree = frame(&mut ui);
    assert!(tree.contains("设备列表"));
    assert!(!tree.contains("返回列表"));
    ui.simulate_resize(size(px(780.), px(336.)));
    frame(&mut ui);
    assert!(ui.debug_bounds("device-list").unwrap().size.height >= px(136.));
    ui.simulate_resize(size(px(365.), px(720.)));
    assert!(frame(&mut ui).contains("返回列表"));
    ui.simulate_keystrokes("escape");
    assert!(frame(&mut ui).contains("设备列表"));
    window
        .update(&mut ui, |page, w, _| {
            assert_eq!(page.demo.list.position(), Some(1));
            w.remove_window();
        })
        .unwrap();
}
