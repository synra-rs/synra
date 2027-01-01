//! Exercise both GPUI action dispatch and the scoped keymap, using a real
//! temporary profile so a blocked save cannot silently change the device name.
use super::*;
use crate::live::test_session::{Session, wait_for};
use crate::workspace::actions::{OpenSearch, SaveSettings};
use gpui::{EntityInputHandler, Focusable, VisualTestContext};

#[gpui::test]
fn keyboard_and_actions_share_the_editor_and_modal_guards(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Settings);
    let window = session.window;
    let host = session.slot.get().unwrap();
    let original = host.snapshot().local_name.clone();
    let field = window
        .update(cx, |v, w, cx| {
            v.edit_profile(Field::Name, w, cx);
            let input = v.settings.editor.as_ref().unwrap().field.clone();
            input.update(cx, |field, cx| {
                let end = field.text_length_utf16(w, cx).unwrap();
                field.replace_and_mark_text_in_range(Some(0..end), "shu", Some(3..3), w, cx);
            });
            input
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_keystrokes("ctrl-k ctrl-s");
    visual.dispatch_action(OpenSearch);
    visual.dispatch_action(SaveSettings);
    window
        .update(cx, |v, w, cx| {
            assert!(field.focus_handle(cx).is_focused(w));
            assert!(v.palette.is_none() && v.settings.saving.is_none());
            assert!(field.read(cx).composing());
            field.update(cx, |field, cx| {
                field.replace_text_in_range(None, "书房电脑", w, cx)
            });
        })
        .unwrap();
    visual.simulate_keystrokes("ctrl-k");
    visual.dispatch_action(SaveSettings);
    visual.simulate_keystrokes("ctrl-s");
    window
        .update(cx, |v, w, cx| {
            let search = v.palette.as_ref().expect("workspace shortcut");
            assert!(search.field.focus_handle(cx).is_focused(w));
            assert!(v.settings.saving.is_none());
            assert_eq!(host.snapshot().local_name, original);
        })
        .unwrap();
    visual.simulate_keystrokes("escape ctrl-s");
    cx.run_until_parked();
    wait_for(host, |s| s.local_name == "书房电脑");
    window
        .update(cx, |v, _, _| {
            assert!(v.settings.editor.is_none() && v.settings.error.is_none());
        })
        .unwrap();
    session.close(cx);
}
