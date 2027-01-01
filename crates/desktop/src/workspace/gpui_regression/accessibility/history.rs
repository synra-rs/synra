use super::*;
use crate::model::Filter;
use gpui::{px, size};
use std::time::Duration;

fn click_clear_history(visual: &mut VisualTestContext) {
    tree(visual);
    let trigger = visual.debug_bounds("more-actions").unwrap();
    let browser = visual.debug_bounds("device-browser").unwrap();
    assert!(trigger.right() <= browser.right());
    visual.simulate_mouse_move(trigger.center(), None, Default::default());
    visual
        .background_executor
        .advance_clock(Duration::from_millis(200));
    visual.run_until_parked();
    let menu = tree(visual);
    named(&menu, "Button", "清空失效");
    let panel = visual.debug_bounds("action-panel").unwrap();
    visual.simulate_mouse_move(panel.center(), None, Default::default());
    visual.simulate_click(panel.center(), Default::default());
}

#[gpui::test]
fn clear_history_counts_hidden_rows_and_cancels_when_the_set_changes(cx: &mut TestAppContext) {
    let profile = tempfile::tempdir().unwrap();
    let host = super::devices::loopback_host(&profile);
    cx.update(|cx| cx.set_global(crate::language::Current(Language::Chinese)));
    let window = open(cx);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_accessibility_activation();
    visual.simulate_resize(size(px(860.), px(620.)));
    window
        .update(cx, |view, _, cx| {
            let mut rows = [0, 1, 2, 3, 4].map(|i| view.devices.at(i).unwrap().clone());
            for (i, row) in rows.iter_mut().enumerate() {
                row.paired = i == 0;
                row.blocked = i == 1;
                row.online = false;
            }
            let mut snapshot = host.snapshot();
            let state = Arc::make_mut(&mut snapshot);
            state.nearby = Arc::new([rows[2].device_id].into());
            state.devices = rows.into();
            view.devices
                .update(state.devices.clone(), state.nearby.clone());
            view.devices.set_filter(Filter::Paired);
            assert_eq!(view.devices.len(), 1);
            view.live.snapshot = Some(snapshot);
            cx.notify();
        })
        .unwrap();

    click_clear_history(&mut visual);
    let frame = tree(&mut visual);
    assert!(visual.debug_bounds("action-panel").is_none());
    let modal = named(&frame, "AlertDialog", "清空所有曾见记录？");
    assert!(
        modal["description"]
            .as_str()
            .unwrap()
            .contains("共 2 条曾见记录")
    );
    assert_eq!(focused(&frame, "gpui_focus")["label"], "取消");
    visual.simulate_keystrokes("escape");
    tree(&mut visual);
    window
        .read_with(cx, |v, _| {
            assert!(v.live.confirm.is_none());
            assert_eq!(v.devices.total(), 5);
        })
        .unwrap();

    click_clear_history(&mut visual);
    tree(&mut visual);
    window
        .update(cx, |v, w, cx| {
            let token = v.live.confirm.as_ref().unwrap().decision.token;
            let state = Arc::make_mut(v.live.snapshot.as_mut().unwrap());
            Arc::make_mut(&mut state.nearby).insert(state.devices[3].device_id);
            v.follow_device_focus(w, cx);
            assert!(v.live.confirm.is_none());
            v.decide_device(token, true, w, cx);
            assert!(!v.command_pending());
            let state = Arc::make_mut(v.live.snapshot.as_mut().unwrap());
            Arc::make_mut(&mut state.nearby).insert(state.devices[4].device_id);
            v.devices
                .update(state.devices.clone(), state.nearby.clone());
            cx.notify();
        })
        .unwrap();
    click_clear_history(&mut visual);
    tree(&mut visual);
    assert!(
        visual.debug_bounds("action-panel").is_some(),
        "disabled entry ran"
    );
    window
        .read_with(cx, |v, _| {
            assert!(v.live.confirm.is_none() && !v.command_pending());
        })
        .unwrap();
    close(window, cx);
}
