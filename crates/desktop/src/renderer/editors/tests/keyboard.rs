//! Exercise tab navigation inside a viewport shorter than two text forms.
use super::*;
use gpui::WindowHandle;

fn draw(window: WindowHandle<Surface>, cx: &mut TestAppContext) {
    cx.run_until_parked();
    AnyWindowHandle::from(window)
        .update(cx, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();
}

fn tab(window: WindowHandle<Surface>, cx: &mut TestAppContext, backwards: bool) {
    window
        .update(cx, |_, w, cx| {
            if backwards {
                w.focus_prev(cx);
            } else {
                w.focus_next(cx);
            }
        })
        .unwrap();
    draw(window, cx);
}

#[gpui::test]
fn tab_reveals_editors_and_submit_buttons_without_resetting_manual_scroll(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, cx| {
        let mut surface = Surface::default();
        surface.replace(fields(1, 4, "send"), cx).unwrap();
        surface
    });
    draw(window, cx);
    // Tab order is field, submit, field, submit...
    for _ in 0..5 {
        tab(window, cx, false);
    }
    let editor_offset = window
        .update(cx, |s, w, cx| {
            assert!(s.editors.get(3).unwrap().focus_handle(cx).is_focused(w));
            let offset = s.scroll.offset().y;
            assert!(
                offset < -px(100.),
                "third editor is below the fold: {offset:?}"
            );
            offset
        })
        .unwrap();
    tab(window, cx, false);
    window
        .update(cx, |s, _, cx| {
            assert!(
                s.scroll.offset().y < editor_offset,
                "submit is below its editor"
            );
            s.scroll.set_offset(Default::default());
            s.replace(fields(1, 4, "send"), cx).unwrap();
        })
        .unwrap();
    draw(window, cx);
    window
        .update(cx, |s, _, _| {
            assert_eq!(
                s.scroll.offset().y,
                px(0.),
                "a passive refresh must not snap back"
            );
        })
        .unwrap();
    tab(window, cx, true);
    window
        .update(cx, |s, _, _| assert!(s.scroll.offset().y < -px(100.)))
        .unwrap();
    for _ in 0..4 {
        tab(window, cx, true);
    }
    window
        .update(cx, |s, w, cx| {
            assert!(s.editors.get(1).unwrap().focus_handle(cx).is_focused(w));
            assert!(s.scroll.offset().y > -px(45.));
            w.remove_window();
        })
        .unwrap();
}
