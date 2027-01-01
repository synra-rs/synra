//! Two temporary profiles, a real component and a GPUI window with no OS writer.
use super::*;
use parking_lot::Mutex;
use serde_json::json;
use std::sync::Arc;
use synra_host::{Pairing, PairingAction, RequestId, ReviewAction};

#[gpui::test]
#[ignore = "requires scripts/starter.ps1"]
fn granted_clipboard_write_skips_the_prompt(cx: &mut TestAppContext) {
    exercise(cx, ReviewAction::WriteClipboard);
}

#[gpui::test]
#[ignore = "requires scripts/starter.ps1"]
fn granted_browser_dispatch_uses_the_canonical_address(cx: &mut TestAppContext) {
    exercise(cx, ReviewAction::OpenUrl);
}

#[gpui::test]
#[ignore = "requires scripts/starter.ps1"]
fn review_selection_without_reading_the_clipboard(cx: &mut TestAppContext) {
    exercise(cx, ReviewAction::ReadSelection);
}

#[gpui::test]
#[ignore = "requires scripts/starter.ps1"]
fn register_locally_and_review_application_before_launch(cx: &mut TestAppContext) {
    exercise(cx, ReviewAction::OpenApplication);
}

pub(super) fn exercise(cx: &mut TestAppContext, action: ReviewAction) {
    let shortcut = action == ReviewAction::SimulateKeys;
    let variable = if shortcut {
        "SYNRA_HOTKEY_PACKAGE"
    } else {
        "SYNRA_STARTER_PACKAGE"
    };
    let package = PathBuf::from(std::env::var_os(variable).unwrap());
    let sender = Session::open(cx, Page::Plugins);
    let receiver = Session::open(cx, Page::Plugins);
    let a = sender.slot.get().unwrap();
    let b = receiver.slot.get().unwrap();
    if shortcut {
        a.emulate_controller(true).unwrap();
    }
    let writes = Arc::new(Mutex::new(Vec::new()));
    let recorded = writes.clone();
    let selection = action == ReviewAction::ReadSelection;
    if selection {
        b.record_selection(Arc::new(|| Some("local selection".into())))
            .unwrap();
    } else {
        b.record_action(
            action,
            Arc::new(move |text| {
                recorded.lock().push(text.to_owned());
                true
            }),
        )
        .unwrap();
    }
    let network = |name: &str| !name.starts_with("platform:");
    let key = install_with(&sender, package.clone(), cx, network);
    install_with(&receiver, package, cx, |name| {
        network(name) || name == action.capability()
    });
    let target = b.snapshot().local_id;
    a.discover_local(b).unwrap();
    poll(|| a.snapshot().nearby.contains(&target).then_some(()));
    a.pairing(PairingAction::Start(target)).unwrap();
    let offer = poll(|| match &b.snapshot().pairing {
        Some(Pairing::Incoming(offer)) => Some(offer.id),
        _ => None,
    });
    b.pairing(PairingAction::Accept(offer)).unwrap();
    poll(|| {
        a.snapshot()
            .devices
            .iter()
            .any(|d| d.paired && d.device_id == target)
            .then_some(())
    });
    let text = if shortcut {
        use futures_lite::future::block_on;
        let mut page = block_on(a.open_plugin_page(key)).unwrap();
        for node in [10, 100] {
            let click = page.session().unwrap().activation(node).unwrap();
            let update = block_on(page.activate(&click).unwrap());
            page.apply(update).unwrap();
        }
        String::from("Ctrl+C")
    } else {
        let (name, mut args, text) = match action {
            ReviewAction::ReadSelection => (
                "starter.clipboard-read-selection",
                json!({}),
                "local selection".into(),
            ),
            ReviewAction::SendSelection | ReviewAction::SimulateKeys => {
                unreachable!("Hotkey uses its own panel")
            }
            ReviewAction::OpenApplication => {
                let path = receiver.temp.path().join("Sketch.exe");
                std::fs::write(&path, b"MZ inert fixture").unwrap();
                receiver
                    .window
                    .update(cx, |view, w, cx| {
                        view.navigate(Page::Settings, w, cx);
                        view.live.snapshot = Some(b.snapshot());
                        view.settings.applications.candidate = Some(path.clone());
                        view.confirm_application(&path, w, cx);
                    })
                    .unwrap();
                cx.run_until_parked();
                let local = poll(|| b.snapshot().applications.first().cloned());
                let id = format!("synra-app-{}", local.id);
                (
                    "starter.apps-open",
                    json!({"appId":id}),
                    path.to_str().unwrap().to_owned(),
                )
            }
            ReviewAction::WriteClipboard => (
                "starter.clipboard-write",
                json!({"text":"a".repeat(1024)}),
                "a".repeat(1024),
            ),
            ReviewAction::OpenUrl => (
                "starter.open-url",
                json!({"url":"https://EXAMPLE.org/中文"}),
                "https://example.org/%E4%B8%AD%E6%96%87".into(),
            ),
        };
        args["target"] = json!(target);
        args["requestId"] = json!("gpui");
        let sent = a.invoke_plugin(key, name, args).unwrap();
        assert_eq!(sent["status"], "queued");
        text
    };
    if matches!(
        action,
        ReviewAction::WriteClipboard | ReviewAction::OpenUrl | ReviewAction::SimulateKeys
    ) {
        poll(|| (!writes.lock().is_empty()).then_some(()));
        assert!(b.snapshot().approval.is_none());
        assert_eq!(writes.lock().as_slice(), &[text]);
        receiver.close(cx);
        sender.close(cx);
        return;
    }
    let prompt = poll(|| b.snapshot().approval.clone());
    let id = prompt.id;
    let window = receiver.window;
    window
        .update(cx, |view, w, cx| {
            view.navigate(Page::Home, w, cx);
            view.apply_snapshot(b.snapshot(), cx);
            assert!(view.live.approval.countdown(id).is_some());
            view.accept_approval(id, cx);
            assert!(!view.command_pending());
            view.open_approval(id, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, w, cx| {
            let review = view.live.approval.text.as_ref().unwrap();
            assert_eq!(review.text.as_ref(), text);
            assert_eq!(
                review.origin.as_deref(),
                match action {
                    ReviewAction::ReadSelection => Some("Sample editor"),
                    ReviewAction::OpenUrl => Some("https://example.org"),
                    ReviewAction::OpenApplication => Some("Sketch.exe"),
                    ReviewAction::SendSelection
                    | ReviewAction::WriteClipboard
                    | ReviewAction::SimulateKeys => None,
                }
            );
            view.navigate(Page::Devices, w, cx);
            assert!(view.live.approval.text.is_none());
            view.navigate(Page::Home, w, cx);
            view.accept_approval(id, cx);
            assert!(!view.command_pending());
            view.open_approval(id, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            view.accept_approval(RequestId::new(), cx);
            assert!(!view.command_pending());
            assert!(writes.lock().is_empty());
            view.accept_approval(id, cx);
            view.accept_approval(id, cx);
            assert!(view.command_pending());
            assert!(view.live.approval.text.is_none());
        })
        .unwrap();
    cx.run_until_parked();
    if selection {
        assert!(writes.lock().is_empty());
        poll(|| b.snapshot().approval.is_none().then_some(()));
    } else {
        assert_eq!(writes.lock().as_slice(), &[text]);
    }
    receiver.close(cx);
    sender.close(cx);
}
