use super::*;
use gpui::{VisualTestContext, point, px};
use std::time::Duration;
use synra_ui::{ActionMenu, MenuEntry};

struct Probe {
    origin: FocusHandle,
    count: usize,
    bottom: bool,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let action = MenuEntry::new("Audit", cx.listener(|this, _, _, _| this.count += 1));
        gpui::div()
            .track_focus(&self.origin)
            .flex()
            .when(self.bottom, |el| el.size_full().items_end())
            .pl(px(240.))
            .child(ActionMenu::new("test".into(), "More", vec![action]))
    }
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.background_executor
        .advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
}

#[gpui::test]
fn hover_menu_preserves_focus_and_accepts_a_pointer_crossing_the_gap(cx: &mut TestAppContext) {
    let window = cx.add_window(|w, cx| {
        let origin = cx.focus_handle();
        origin.focus(w, cx);
        Probe {
            origin,
            count: 0,
            bottom: false,
        }
    });
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    settle(&mut ui);
    let trigger = ui.debug_bounds("more-actions").unwrap();
    let outside = point(px(10.), px(10.));
    ui.simulate_mouse_move(trigger.center(), None, Default::default());
    settle(&mut ui);
    let panel = ui.debug_bounds("action-panel").unwrap();
    assert_eq!(panel.right(), trigger.right());
    window
        .update(&mut ui, |probe, w, _| assert!(probe.origin.is_focused(w)))
        .unwrap();
    ui.simulate_mouse_move(outside, None, Default::default());
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_none());
    ui.simulate_mouse_move(trigger.center(), None, Default::default());
    settle(&mut ui);
    ui.simulate_mouse_move(
        point(trigger.center().x, trigger.bottom() + px(2.)),
        None,
        Default::default(),
    );
    ui.simulate_mouse_move(panel.center(), None, Default::default());
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_some());
    ui.simulate_click(panel.center(), Default::default());
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_none());
    assert_eq!(window.read_with(&ui, |probe, _| probe.count).unwrap(), 1);
    ui.simulate_click(trigger.center(), Default::default());
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_some());
    ui.simulate_click(outside, Default::default());
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_none());
}

#[gpui::test]
fn menu_above_the_trigger_at_the_window_edge_closes_on_escape(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, cx| Probe {
        origin: cx.focus_handle(),
        count: 0,
        bottom: true,
    });
    let mut ui = VisualTestContext::from_window(window.into(), cx);
    settle(&mut ui);
    let trigger = ui.debug_bounds("more-actions").unwrap();
    ui.simulate_click(trigger.center(), Default::default());
    settle(&mut ui);
    let panel = ui.debug_bounds("action-panel").unwrap();
    assert!(panel.bottom() <= trigger.top());
    ui.simulate_keystrokes("escape");
    settle(&mut ui);
    assert!(ui.debug_bounds("action-panel").is_none());
    assert_eq!(window.read_with(&ui, |probe, _| probe.count).unwrap(), 0);
}
