//! Two temporary profiles, a real component and a GPUI window with no OS writer.
use super::*;
use parking_lot::Mutex;
use serde_json::json;
use std::sync::Arc;
use synra_host::{Pairing, PairingAction, RequestId};

#[gpui::test]
#[ignore = "requires scripts/starter.ps1"]
fn only_a_current_visible_review_can_commit(cx: &mut TestAppContext) {
    let package = PathBuf::from(std::env::var_os("SYNRA_STARTER_PACKAGE").unwrap());
    let sender = Session::open(cx, Page::Plugins);
    let receiver = Session::open(cx, Page::Plugins);
    let a = sender.slot.get().unwrap();
    let b = receiver.slot.get().unwrap();
    let writes = Arc::new(Mutex::new(Vec::new()));
    let recorded = writes.clone();
    b.record_clipboard(Arc::new(move |text| {
        recorded.lock().push(text.to_owned());
        true
    }))
    .unwrap();
    let network = |name: &str| !name.starts_with("platform:");
    let key = install_with(&sender, package.clone(), cx, network);
    install_with(&receiver, package, cx, |name| {
        network(name) || name == "platform:write-clipboard"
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
    let text = "a".repeat(1024);
    let args = json!({"target":target,"requestId":"gpui","text":text});
    let sent = a
        .invoke_plugin(key, "starter.clipboard-write", args)
        .unwrap();
    assert_eq!(sent["status"], "queued");
    let prompt = poll(|| b.snapshot().clipboard.clone());
    let id = prompt.id;
    let window = receiver.window;
    window
        .update(cx, |view, w, cx| {
            view.navigate(Page::Home, w, cx);
            view.live.snapshot = Some(b.snapshot());
            view.accept_clipboard(id, cx);
            assert!(!view.command_pending());
            view.open_clipboard(id, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, w, cx| {
            let review = view.live.clipboard.text.as_ref().unwrap();
            assert_eq!(review.text.as_ref(), text);
            view.navigate(Page::Devices, w, cx);
            assert!(view.live.clipboard.text.is_none());
            view.navigate(Page::Home, w, cx);
            view.accept_clipboard(id, cx);
            assert!(!view.command_pending());
            view.open_clipboard(id, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            view.accept_clipboard(RequestId::new(), cx);
            assert!(!view.command_pending());
            assert!(writes.lock().is_empty());
            view.accept_clipboard(id, cx);
            view.accept_clipboard(id, cx);
            assert!(view.command_pending());
            assert!(view.live.clipboard.text.is_none());
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(writes.lock().as_slice(), &[text]);
    receiver.close(cx);
    sender.close(cx);
}
