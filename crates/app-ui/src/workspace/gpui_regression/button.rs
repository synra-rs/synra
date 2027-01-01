//! GPUI pairs Enter/Space down and up across frames. A busy interval must
//! invalidate that press, even when the same action becomes available again.
use super::*;
use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, PlatformInput, VisualTestContext, point, px,
};
use synra_ui::{ButtonStyle, palette::DARK};

struct Form {
    focus: FocusHandle,
    count: usize,
    busy: bool,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        DARK.button("save", "Save changes", ButtonStyle::Primary)
            .track_focus(&self.focus)
            .on_click(cx.listener(|this, _, _, _| this.count += 1))
            .when(self.busy, |button| button.loading("Saving…"))
    }
}

#[gpui::test]
fn a_waiting_button_cannot_be_activated_by_a_previous_press(cx: &mut TestAppContext) {
    let window = cx.add_window(|w, cx| {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        Form {
            focus,
            count: 0,
            busy: false,
        }
    });
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let show = |visual: &mut VisualTestContext, busy| {
        window
            .update(visual, |view, _, cx| {
                view.busy = busy;
                cx.notify();
            })
            .unwrap();
        visual.update(|w, cx| w.draw(cx).clear(cx));
    };
    let click = point(px(10.), px(10.));
    show(&mut visual, false);
    visual.simulate_mouse_down(click, MouseButton::Left, Default::default());
    show(&mut visual, true);
    show(&mut visual, false);
    visual.simulate_mouse_up(click, MouseButton::Left, Default::default());
    show(&mut visual, true);
    visual.simulate_click(click, Default::default());
    visual.update(|w, cx| {
        crate::smoke::press_key(w, cx, "enter");
        crate::smoke::press_key(w, cx, "space");
    });
    show(&mut visual, false);
    window
        .update(&mut visual, |v, w, cx| {
            assert_eq!(v.count, 0, "pending mouse and busy clicks");
            v.focus.focus(w, cx);
        })
        .unwrap();
    show(&mut visual, false);
    visual.update(|w, cx| {
        w.dispatch_keystroke(Keystroke::parse("space").unwrap(), cx);
    });
    show(&mut visual, true);
    show(&mut visual, false);
    visual.update(|w, cx| {
        let keystroke = Keystroke::parse("space").unwrap();
        w.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: true,
                prefer_character_input: false,
            }),
            cx,
        );
        w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    });
    window
        .update(&mut visual, |v, w, cx| {
            assert_eq!(v.count, 0);
            v.focus.focus(w, cx);
        })
        .unwrap();
    show(&mut visual, false);
    visual.update(|w, cx| {
        crate::smoke::press_key(w, cx, "enter");
        crate::smoke::press_key(w, cx, "space");
    });
    window
        .update(&mut visual, |v, w, _| {
            assert_eq!(v.count, 2);
            w.remove_window();
        })
        .unwrap();
}
