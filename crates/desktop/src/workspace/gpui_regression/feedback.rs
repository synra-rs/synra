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
