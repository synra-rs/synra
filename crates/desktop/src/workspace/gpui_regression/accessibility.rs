//! Inspect the semantics delivered by GPUI, independently of OS screen readers.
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

#[gpui::test]
fn focus_and_selection_follow_the_device_and_its_confirmation(cx: &mut TestAppContext) {
    let profile = tempfile::tempdir().unwrap();
    let host = Host::start(HostConfig {
        directory: profile.path().to_owned(),
        display_name: None,
        network: Network::Loopback,
    })
    .unwrap();
    for lang in [Language::Chinese, Language::English] {
        cx.update(|cx| cx.set_global(crate::language::Current(lang)));
        let window = open(cx);
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.simulate_accessibility_activation();
        window
            .update(cx, |view, w, cx| view.focus_page(w, cx))
            .unwrap();
        let search = tree(&mut visual);
        let field = named(&search, "TextInput", crate::language::search_label(lang));
        assert_eq!(focused(&search, "gpui_focus"), field);

        window
            .update(cx, |view, w, cx| view.list_focus.focus(w, cx))
            .unwrap();
        visual.simulate_keystrokes("down");
        let list = tree(&mut visual);
        let panel = named(&list, "ListBox", lang.text("设备列表", "Device list"));
        assert_eq!(focused(&list, "gpui_focus"), panel);
        let selected = focused(&list, "active_descendant_focus");
        assert_eq!(selected["role"], "ListBoxOption");
        assert_eq!(selected["selected"], true);

        // Supply a fixed relationship to the real dialog without mutating any device.
        let name = window
            .update(cx, |view, w, cx| {
                let row = view.devices.current().unwrap().clone();
                assert!(
                    selected["label"]
                        .as_str()
                        .unwrap()
                        .contains(&row.display_name)
                );
                let mut snapshot = host.snapshot();
                Arc::make_mut(&mut snapshot).devices = vec![row.clone()].into();
                view.live.snapshot = Some(snapshot);
                view.review_device(row.device_id, device::Change::Forget, w, cx);
                row.display_name
            })
            .unwrap();
        let dialog = tree(&mut visual);
        let title = lang.text("解除设备配对？", "Unpair this device?");
        let modal = named(&dialog, "AlertDialog", title);
        assert!(modal["description"].as_str().unwrap().contains(&name));
        assert_eq!(
            focused(&dialog, "gpui_focus")["label"],
            lang.text("取消", "Cancel")
        );
        assert!(dialog["active_descendant_focus"].is_null());
        for key in ["tab", "shift-tab"] {
            visual.simulate_keystrokes(key);
            let frame = tree(&mut visual);
            let expected = if key == "tab" {
                lang.text("解除配对", "Unpair")
            } else {
                lang.text("取消", "Cancel")
            };
            assert_eq!(focused(&frame, "gpui_focus")["label"], expected);
        }
        visual.simulate_keystrokes("escape");
        let restored = tree(&mut visual);
        assert_eq!(focused(&restored, "gpui_focus")["role"], "ListBox");
        assert_eq!(
            focused(&restored, "active_descendant_focus")["label"],
            selected["label"]
        );
        close(window, cx);
    }
}
