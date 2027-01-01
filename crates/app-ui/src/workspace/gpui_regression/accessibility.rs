//! Inspect the semantics delivered by GPUI, independently of OS screen readers.
mod devices;
#[cfg(debug_assertions)]
mod history;

use super::*;
use gpui::VisualTestContext;
use serde_json::Value;
use synra_host::{Host, HostConfig, Language, Network};

fn tree(cx: &mut VisualTestContext) -> Value {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(window.is_a11y_active());
        serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
    })
}

fn focused<'a>(tree: &'a Value, key: &str) -> &'a Value {
    let id = tree[key].as_str().expect("focus is missing");
    &tree["nodes"][id]["aria"]
}

fn named<'a>(tree: &'a Value, role: &str, label: &str) -> &'a Value {
    let mut matching = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .filter(|aria| aria["role"] == role && aria["label"] == label);
    let aria = matching
        .next()
        .unwrap_or_else(|| panic!("missing {role}: {label}"));
    assert!(matching.next().is_none(), "duplicate {role}: {label}");
    aria
}

#[cfg(debug_assertions)]
#[gpui::test]
fn settings_tab_reveals_actions_without_resetting_manual_scroll(cx: &mut TestAppContext) {
    use gpui::{px, size};
    let profile = tempfile::tempdir().unwrap();
    let config = HostConfig {
        directory: profile.path().to_owned(),
        display_name: None,
        network: Network::Loopback,
    };
    let host = Host::start(config.clone()).unwrap();
    cx.update(|cx| cx.set_global(crate::language::Current(Language::English)));
    let window = open(cx);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_accessibility_activation();
    visual.simulate_resize(size(px(860.), px(620.)));
    window
        .update(cx, |view, w, cx| {
            view.page = Page::Settings;
            view.source = Source::Live(config, Default::default());
            view.live.snapshot = Some(host.snapshot());
            view.focus_page(w, cx);
            cx.notify();
        })
        .unwrap();
    let _ = tree(&mut visual);
    let scroll = window
        .read_with(cx, |v, _| v.settings.scroll.clone())
        .unwrap();

    let advance = |visual: &mut VisualTestContext, key: &str, target: &str| {
        for _ in 0..24 {
            visual.simulate_keystrokes(key);
            if focused(&tree(visual), "gpui_focus")["label"] == target {
                return;
            }
        }
        panic!("could not focus {target}");
    };
    let visible = |visual: &mut VisualTestContext, selector| {
        let _ = tree(visual);
        let bounds = visual.debug_bounds(selector).unwrap();
        let viewport = scroll.bounds();
        bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom()
    };
    let toggle = "Advanced settings · Plugins and diagnostics · Collapsed";
    let closed = tree(&mut visual);
    assert!(!closed.to_string().contains("Choose a local app"));
    advance(&mut visual, "tab", toggle);
    assert!(visible(&mut visual, "settings-toggle"));
    visual.update(|w, cx| crate::smoke::press_key(w, cx, "enter"));
    let expanded = tree(&mut visual);
    named(
        &expanded,
        "Button",
        "Advanced settings · Plugins and diagnostics · Expanded",
    );
    named(&expanded, "Button", "Publisher keys");
    assert!(scroll.max_offset().y > px(0.));
    assert!(!visible(&mut visual, "settings-choose-application"));
    advance(&mut visual, "tab", "Choose a local app…");
    assert!(visible(&mut visual, "settings-choose-application"));
    let bottom = scroll.offset();
    scroll.set_offset(Default::default());
    let _ = tree(&mut visual);
    assert_eq!(scroll.offset().y, px(0.));
    scroll.set_offset(bottom);
    advance(&mut visual, "shift-tab", "Publisher keys");
    assert!(visible(&mut visual, "settings-heading"));
    close(window, cx);
}

#[gpui::test]
fn event_dialog_keeps_one_record_and_returns_to_search(cx: &mut TestAppContext) {
    use synra_host::diagnostics::CAPACITY;
    let profile = tempfile::tempdir().unwrap();
    let config = HostConfig {
        directory: profile.path().to_owned(),
        display_name: Some("private-test-name".into()),
        network: Network::Loopback,
    };
    let host = Host::start(config.clone()).unwrap();
    let journal = host.diagnostics();
    for lang in [Language::Chinese, Language::English] {
        cx.update(|cx| cx.set_global(crate::language::Current(lang)));
        let window = open(cx);
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.simulate_accessibility_activation();
        journal.mark_home_ready();
        window
            .update(cx, |view, w, cx| {
                view.page = Page::Settings;
                view.source = Source::Live(config.clone(), Default::default());
                view.live.snapshot = Some(host.snapshot());
                view.show_journal(journal.clone(), w, cx);
            })
            .unwrap();
        let _ = tree(&mut visual);
        visual.simulate_keystrokes("ctrl-enter");
        let dialog = tree(&mut visual);
        let heading = lang.text("事件信息", "Event info");
        let info = named(&dialog, "Dialog", heading);
        let captured = info["description"].as_str().unwrap();
        assert!(!captured.contains("private-test-name"));
        assert_eq!(
            focused(&dialog, "gpui_focus")["label"],
            lang.text("关闭", "Close")
        );
        for _ in 0..=CAPACITY {
            journal.mark_home_ready();
        }
        window
            .update(cx, |view, _, cx| {
                view.show_diagnostics(false, cx);
                view.show_diagnostics(true, cx);
                let id = view.settings.event.as_ref().unwrap().view.read(cx).entry.id;
                assert!(journal.after(0).first().unwrap().id > id);
            })
            .unwrap();
        visual.simulate_keystrokes("ctrl-k ctrl-1 tab");
        let overlay = tree(&mut visual);
        assert_eq!(named(&overlay, "Dialog", heading)["description"], captured);
        assert_eq!(
            focused(&overlay, "gpui_focus")["label"],
            lang.text("复制此事件", "Copy event")
        );
        visual.update(|w, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
            w.dispatch_keystroke(gpui::Keystroke::parse("enter").unwrap(), cx);
            assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "before");
            w.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent {
                    keystroke: gpui::Keystroke::parse("enter").unwrap(),
                }),
                cx,
            );
        });
        let copy = visual.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert_eq!(copy.trim(), captured.trim());
        visual.simulate_keystrokes("escape");
        let restored = tree(&mut visual);
        assert_eq!(focused(&restored, "gpui_focus")["role"], "TextInput");
        visual.simulate_keystrokes("escape");
        window
            .update(cx, |view, _, _| {
                assert!(view.settings.diagnostics.is_none() && view.settings.event.is_none());
                assert_eq!(view.page, Page::Settings);
            })
            .unwrap();
        close(window, cx);
    }
}
