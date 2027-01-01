use super::*;

pub(super) fn loopback_host(profile: &tempfile::TempDir) -> Host {
    Host::start(HostConfig {
        directory: profile.path().to_owned(),
        display_name: None,
        network: Network::Loopback,
    })
    .unwrap()
}

#[gpui::test]
fn focus_and_selection_follow_the_device_and_its_confirmation(cx: &mut TestAppContext) {
    let profile = tempfile::tempdir().unwrap();
    let host = loopback_host(&profile);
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

#[gpui::test]
fn seen_device_confirmation_closes_on_rediscovery(cx: &mut TestAppContext) {
    let profile = tempfile::tempdir().unwrap();
    let host = loopback_host(&profile);
    cx.update(|cx| cx.set_global(crate::language::Current(Language::Chinese)));
    let window = open(cx);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_accessibility_activation();
    window
        .update(cx, |view, w, cx| {
            let mut row = view.devices.at(0).unwrap().clone();
            row.paired = false;
            row.blocked = false;
            row.online = false;
            let mut snapshot = host.snapshot();
            Arc::make_mut(&mut snapshot).devices = vec![row.clone()].into();
            view.devices.replace(snapshot.devices.clone());
            view.devices.set_filter(crate::model::Filter::Seen);
            view.devices.select(row.device_id);
            view.live.snapshot = Some(snapshot);
            view.list_focus.focus(w, cx);
        })
        .unwrap();
    tree(&mut visual);
    visual.simulate_keystrokes("tab");
    let collapsed = tree(&mut visual);
    assert_eq!(
        focused(&collapsed, "gpui_focus")["label"],
        "设备管理 · ID · 移除记录 · 已折叠"
    );
    assert!(!collapsed.to_string().contains("复制 ID"));
    visual.update(|w, cx| crate::smoke::press_key(w, cx, "enter"));
    named(&tree(&mut visual), "Button", "复制 ID");
    visual.simulate_keystrokes("tab");
    assert_eq!(
        focused(&tree(&mut visual), "gpui_focus")["label"],
        "移除记录"
    );
    visual.update(|w, cx| crate::smoke::press_key(w, cx, "enter"));
    let dialog = tree(&mut visual);
    named(&dialog, "AlertDialog", "移除曾见记录？");
    assert_eq!(focused(&dialog, "gpui_focus")["label"], "取消");
    window
        .update(cx, |view, w, cx| {
            let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.nearby = Arc::new([snapshot.devices[0].device_id].into());
            view.devices
                .update(snapshot.devices.clone(), snapshot.nearby.clone());
            view.follow_device_focus(w, cx);
            assert!(view.live.confirm.is_none());
            assert_eq!(view.devices.len(), 0);
        })
        .unwrap();
    close(window, cx);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn middle_click_reviews_only_the_clicked_history_row(cx: &mut TestAppContext) {
    use crate::{model::Filter, screen::ROW_HEIGHT};
    use gpui::{MouseButton, point, px};

    let profile = tempfile::tempdir().unwrap();
    let host = loopback_host(&profile);
    cx.update(|cx| cx.set_global(crate::language::Current(Language::Chinese)));
    let window = open(cx);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_accessibility_activation();
    let (first, target) = window
        .update(cx, |view, _, _| {
            let mut rows = [0, 1].map(|i| view.devices.at(i).unwrap().clone());
            for row in &mut rows {
                row.paired = false;
                row.blocked = false;
                row.online = false;
            }
            let ids = (rows[0].device_id, rows[1].device_id);
            let mut snapshot = host.snapshot();
            Arc::make_mut(&mut snapshot).devices = rows.into();
            view.live.snapshot = Some(snapshot);
            ids
        })
        .unwrap();

    for group in [
        Filter::All,
        Filter::Seen,
        Filter::Paired,
        Filter::Nearby,
        Filter::Blocked,
    ] {
        window
            .update(cx, |view, _, cx| {
                let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
                let row = &mut Arc::make_mut(&mut snapshot.devices)[1];
                row.paired = group == Filter::Paired;
                row.blocked = group == Filter::Blocked;
                snapshot.nearby = if group == Filter::Nearby {
                    Arc::new([target].into())
                } else {
                    Arc::default()
                };
                view.devices
                    .update(snapshot.devices.clone(), snapshot.nearby.clone());
                view.devices.set_filter(if group == Filter::Seen {
                    Filter::Seen
                } else {
                    Filter::All
                });
                view.devices.select(first);
                cx.notify();
            })
            .unwrap();
        tree(&mut visual);
        let list = visual.debug_bounds("devices-list").unwrap();
        let at = point(list.center().x, list.top() + px(1.5 * ROW_HEIGHT));
        let click = |visual: &mut VisualTestContext, button| {
            visual.simulate_mouse_down(at, button, Default::default());
            tree(visual);
            visual.simulate_mouse_up(at, button, Default::default());
            tree(visual)
        };
        let unchanged = |cx: &mut TestAppContext| {
            window
                .read_with(cx, |view, _| {
                    assert!(view.devices.is_selected(first));
                    assert!(view.live.confirm.is_none());
                })
                .unwrap();
        };
        click(&mut visual, MouseButton::Right);
        unchanged(cx);
        let frame = click(&mut visual, MouseButton::Middle);
        if !matches!(group, Filter::All | Filter::Seen) {
            unchanged(cx);
            continue;
        }
        let dialog = named(&frame, "AlertDialog", "移除曾见记录？");
        assert!(
            dialog["description"]
                .as_str()
                .unwrap()
                .contains(&target.to_string())
        );
        assert_eq!(focused(&frame, "gpui_focus")["label"], "取消");
        visual.simulate_keystrokes("escape");
        let restored = tree(&mut visual);
        assert_eq!(focused(&restored, "gpui_focus")["role"], "ListBox");
        window
            .read_with(cx, |view, _| {
                assert!(view.devices.is_selected(target));
                assert_eq!(view.devices.len(), 2);
                assert!(view.live.confirm.is_none());
            })
            .unwrap();
    }
    close(window, cx);
}

#[gpui::test]
fn compact_details_require_explicit_selection_and_back_preserves_the_row(cx: &mut TestAppContext) {
    use gpui::{px, size};
    cx.update(|cx| cx.set_global(crate::language::Current(Language::Chinese)));
    let window = open(cx);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_accessibility_activation();
    visual.simulate_resize(size(px(360.), px(720.)));
    let list = tree(&mut visual);
    named(&list, "ListBox", "设备列表");
    assert!(!list.to_string().contains("返回列表"));
    window
        .update(cx, |view, w, cx| view.focus_page(w, cx))
        .unwrap();
    visual.simulate_keystrokes("down enter");
    let details = tree(&mut visual);
    named(&details, "Button", "返回列表");
    let id = window
        .update(cx, |view, _, _| view.device_detail.unwrap())
        .unwrap();
    visual.simulate_resize(size(px(920.), px(660.)));
    named(&tree(&mut visual), "ListBox", "设备列表");
    visual.simulate_resize(size(px(360.), px(720.)));
    named(&tree(&mut visual), "Button", "返回列表");
    visual.simulate_keystrokes("escape");
    named(&tree(&mut visual), "ListBox", "设备列表");
    window
        .update(cx, |view, w, _| {
            assert!(view.device_detail.is_none());
            assert!(view.devices.is_selected(id));
            assert!(view.list_focus.is_focused(w));
        })
        .unwrap();
    close(window, cx);
}
