//! Real file transfer, Wasm file list, foreground gesture and GPUI review.
//! Keep the plugin worker off the GPUI test scheduler until the click is published.
use super::*;
use futures_lite::future::block_on;
use synra_host::{Pairing, PairingAction, TransferAction, TransferState};

#[gpui::test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn embedded_file_click_reviews_a_replacement(cx: &mut TestAppContext) {
    exercise(cx, true);
}

#[gpui::test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn desktop_file_click_reviews_a_new_plugin(cx: &mut TestAppContext) {
    exercise(cx, false);
}

fn exercise(cx: &mut TestAppContext, embedded: bool) {
    let receiver = Session::open(cx, Page::Home);
    let sender = Session::open(cx, Page::Home);
    let host = receiver.slot.get().unwrap();
    let peer = sender.slot.get().unwrap();
    let package = PathBuf::from(std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap());
    let key = install(&receiver, package.clone(), cx);
    let incoming = sender.temp.path().join("received.SYNRA");
    let file = if embedded {
        package
    } else {
        synra_host::plugin_fixture(sender.temp.path(), ID, "1.0.0", &[]).unwrap()
    };
    std::fs::copy(file, &incoming).unwrap();
    let target = host.snapshot().local_id;
    peer.discover_local(host).unwrap();
    poll(|| peer.snapshot().nearby.contains(&target).then_some(()));
    peer.pairing(PairingAction::Start(target)).unwrap();
    let request = poll(|| match &host.snapshot().pairing {
        Some(Pairing::Incoming(offer)) => Some(offer.id),
        _ => None,
    });
    host.pairing(PairingAction::Accept(request)).unwrap();
    poll(|| {
        peer.snapshot()
            .devices
            .iter()
            .any(|d| d.paired && d.device_id == target)
            .then_some(())
    });
    std::thread::scope(|scope| {
        let send = scope.spawn(|| peer.send_plugin_fixture(target, &incoming, key.id.as_str()));
        let id = poll(|| {
            host.snapshot()
                .transfers
                .iter()
                .find(|t| t.status == TransferState::Pending)
                .map(|t| t.id)
        });
        host.transfer(TransferAction::Accept(id)).unwrap();
        send.join().unwrap().unwrap();
        poll(|| {
            host.snapshot()
                .transfers
                .iter()
                .any(|t| t.id == id && t.status == TransferState::Received)
                .then_some(())
        });
    });

    let mut page = block_on(host.open_plugin_page(key.clone())).unwrap();
    for node in [1000, 1101] {
        let click = page.session().unwrap().activation(node).unwrap();
        let update = block_on(page.activate(&click).unwrap());
        page.apply(update).unwrap();
    }
    let action = page.take_file_action().unwrap();
    assert_eq!(action.name(), "received.SYNRA");
    let window = receiver.window;
    let ticket = cx.update(|cx| Reservation::acquire(host.snapshot().epoch, &key, cx).unwrap());
    ticket.owner.set(Some(window));
    let source = window
        .update(cx, |view, w, cx| {
            view.navigate(Page::Home, w, cx);
            view.source.clone()
        })
        .unwrap();
    let open = |view: &mut Workspace, cx: &mut gpui::Context<Workspace>| {
        // publish() drives snapshots explicitly. Don't let the background host
        // wake the deterministic GPUI scheduler from a worker thread.
        view.live.subscription = None;
        view.file_action(action, cx);
    };
    let desktop = if embedded {
        window
            .update(cx, |view, w, cx| {
                view.embed_guest(ticket, page, w, cx);
                view.embedded.as_ref().unwrap().update(cx, open);
            })
            .unwrap();
        None
    } else {
        let plugin = cx.add_window(|w, cx| Workspace::new_guest(source, ticket, page, w, cx));
        plugin.update(cx, |view, _, cx| open(view, cx)).unwrap();
        Some(plugin)
    };
    publish(&receiver, cx, |p| p.review.is_some());
    window
        .read_with(cx, |view, _| {
            assert_eq!(view.page, Page::Plugins);
            assert!(view.embedded.is_none());
            let library = &view.live.snapshot.as_ref().unwrap().plugins;
            let review = library.review.as_ref().unwrap();
            assert_eq!(
                review.id.as_str(),
                if embedded { key.id.as_str() } else { ID }
            );
            assert_eq!(review.previous.is_some(), embedded);
            assert_eq!(library.find_by_id(key.id.as_str()).unwrap().key, key);
        })
        .unwrap();
    escape(&receiver, cx);
    publish(&receiver, cx, |p| p.review.is_none());
    if let Some(plugin) = desktop {
        plugin.update(cx, |_, w, _| w.remove_window()).unwrap();
    }
    receiver.close(cx);
    sender.close(cx);
}
