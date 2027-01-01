use super::{HostSlot, Source, Workspace};
use crate::{
    model::{Devices, Filter},
    workspace::Page,
};
use gpui::px;
use gpui::{TestAppContext, VisualTestContext, size};
use std::{sync::Arc, time::Duration};
use synra_host::{DeviceId, Host, Pairing, PairingAction, Snapshot};

mod session;
use session::{seed, wait};

fn open(cx: &mut TestAppContext, host: Arc<Host>) -> gpui::WindowHandle<Workspace> {
    let config = synra_host::HostConfig {
        directory: Default::default(),
        network: synra_host::Network::Loopback,
        display_name: None,
    };
    let source = Source::Live(config, Arc::new(HostSlot::attached(host.clone())));
    cx.add_window(|w, cx| {
        let mut page = Workspace::shell(source, Page::Devices, cx);
        page.layout = crate::layout::Layout::read(w);
        page.apply_snapshot(host.snapshot(), cx);
        page.list_focus.focus(w, cx);
        page
    })
}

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
    assert!(frame(ui).contains("共 2 条曾见记录"));
}

#[gpui::test]
fn one_device_page_supports_narrow_and_wide_confirmation(cx: &mut TestAppContext) {
    for width in [340., 920.] {
        let (_profile, host) = seed();
        let window = open(cx, host.clone());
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
                assert!(page.live.confirm.as_ref().unwrap().apply.is_focused(w));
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
        // GPUI's deterministic test executor must receive publications on this thread.
        let next = wait(&host, |s| s.seen_devices().next().is_none());
        window
            .update(&mut ui, |page, _, cx| page.apply_snapshot(next, cx))
            .unwrap();
        frame(&mut ui);
        window
            .update(&mut ui, |page, w, _| {
                assert_eq!(page.devices.total(), 2);
                assert!(page.live.confirm.is_none());
                w.remove_window();
            })
            .unwrap();
    }
}

#[gpui::test]
fn list_detail_preserves_device_identity_when_resized(cx: &mut TestAppContext) {
    let (_profile, host) = seed();
    let window = open(cx, host.clone());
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
    assert!(frame(&mut ui).contains("返回列表"));
    ui.simulate_resize(size(px(365.), px(720.)));
    assert!(frame(&mut ui).contains("返回列表"));
    ui.simulate_keystrokes("escape");
    assert!(frame(&mut ui).contains("设备列表"));
    ui.simulate_resize(size(px(780.), px(336.)));
    frame(&mut ui);
    assert!(ui.debug_bounds("devices-list").unwrap().size.height >= px(72.));
    window
        .update(&mut ui, |page, w, _| {
            assert_eq!(page.devices.position(), Some(1));
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn desktop_can_start_and_accept_real_pairing_and_invalidates_history(cx: &mut TestAppContext) {
    let (root, receiver) = seed();
    let sender = Arc::new(Host::start(session::config(&root, "sender")).unwrap());
    sender.discover_local(&receiver).unwrap();
    wait(&sender, |s| s.devices.len() == 1 && !s.nearby.is_empty());
    wait(&receiver, |s| s.devices.len() == 5);
    let first = open(cx, sender.clone());
    let second = open(cx, receiver.clone());
    let mut desktop = VisualTestContext::from_window(first.into(), cx);
    let mut phone = VisualTestContext::from_window(second.into(), cx);
    desktop.simulate_accessibility_activation();
    phone.simulate_accessibility_activation();
    desktop.simulate_resize(size(px(920.), px(720.)));
    phone.simulate_resize(size(px(360.), px(700.)));
    frame(&mut phone);
    open_clear(&mut phone);
    assert!(frame(&mut desktop).contains("发起配对"));
    let trigger = desktop.debug_bounds("发起配对").unwrap();
    desktop.simulate_click(trigger.center(), Default::default());
    frame(&mut desktop);
    let offer = wait(&sender, |s| s.pairing.is_some());
    let ask = wait(&receiver, |s| s.pairing.is_some());
    first
        .update(&mut desktop, |page, _, cx| page.apply_snapshot(offer, cx))
        .unwrap();
    second
        .update(&mut phone, |page, _, cx| page.apply_snapshot(ask, cx))
        .unwrap();
    desktop.update(|w, _| w.activate_window());
    assert!(frame(&mut desktop).contains("撤回配对"));
    phone.update(|w, _| w.activate_window());
    let tree = frame(&mut phone);
    assert!(!tree.contains("确认清空"));
    assert!(tree.contains("设备配对") && tree.contains("数字一致，确认配对"));
    let accept = phone.debug_bounds("数字一致，确认配对").unwrap();
    phone.simulate_click(accept.center(), Default::default());
    frame(&mut phone);
    wait(&sender, |s| s.paired_count == 1 && s.pairing.is_none());
    let paired = wait(&receiver, |s| s.paired_count == 2 && s.pairing.is_none());
    assert_eq!(paired.seen_devices().count(), 2);
    first
        .update(&mut desktop, |_, w, _| w.remove_window())
        .unwrap();
    second
        .update(&mut phone, |_, w, _| w.remove_window())
        .unwrap();
}
