//! Discovery and explicit package review against a disposable signed registry.
use super::*;
use crate::smoke::registry::{request, respond};
use std::net::TcpListener;
use synra_host::{KeyDecision, UpdateSources, published_fixture};

fn serve(listener: TcpListener) {
    let (bytes, digest) = published_fixture(ID, "1.2.0", &[], false).unwrap();
    let metadata = serde_json::json!({
        "name": ID,
        "versions": [{"version":"1.2.0", "tarball":"note.tgz", "integrity":digest}]
    })
    .to_string();
    let index = "/plugins/@acme/note.json";
    let reply = |path, bytes: &[u8]| respond(request(&listener, path).unwrap(), bytes).unwrap();
    reply(index, metadata.as_bytes());
    // Simulate a mirror returning the wrong body, then a cancelled review
    // and another explicit attempt. Each attempt must fetch metadata anew.
    for body in [b"wrong".as_slice(), &bytes, &bytes] {
        reply(index, metadata.as_bytes());
        reply("/plugins/@acme/note.tgz", body);
    }
}

fn download(s: &Session, cx: &mut TestAppContext) {
    s.window
        .update(cx, |v, w, cx| {
            let browser = v.plugins.discover.as_ref().unwrap();
            assert!(browser.open && !browser.pending());
            let sources = &v.live.snapshot.as_ref().unwrap().plugins.sources;
            let page = browser.current(sources, cx).unwrap().clone();
            assert_eq!(page.items()[0].id(), ID);
            v.download_listing(&page, 0, w, cx);
        })
        .unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn rejected_body_and_cancelled_review_allow_a_fresh_signed_install(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let source = format!("static:http://{}/plugins", listener.local_addr().unwrap());
    let initial = s.slot.get().unwrap().snapshot().plugins.sources.clone();
    command(
        &s,
        cx,
        Sources(initial, UpdateSources::from_draft(&source).unwrap()),
    );
    publish(&s, cx, |p| p.sources.text() == Some(source.as_str()));
    let server = std::thread::spawn(move || serve(listener));
    s.window
        .update(cx, |v, w, cx| {
            v.open_discovery(w, cx);
            let browser = v.plugins.discover.as_ref().unwrap();
            browser
                .field
                .update(cx, |field, cx| field.reset_entry(ID, cx));
            v.search_plugins(false, w, cx);
        })
        .unwrap();
    cx.run_until_parked();

    download(&s, cx);
    s.window
        .read_with(cx, |v, _| {
            assert!(v.plugins.error.is_some() && !v.plugins.busy());
            assert!(
                v.live
                    .snapshot
                    .as_ref()
                    .unwrap()
                    .plugins
                    .installed
                    .is_empty()
            );
        })
        .unwrap();
    let pending = |p: &PluginLibrary| {
        p.review.as_ref().is_some_and(|r| {
            r.id.as_str() == ID
                && r.version == "1.2.0"
                && r.fingerprint.is_some()
                && r.previous.is_none()
        })
    };
    download(&s, cx);
    publish(&s, cx, pending);
    escape(&s, cx);
    publish(&s, cx, |p| p.review.is_none() && p.installed.is_empty());
    download(&s, cx);
    server.join().unwrap();
    publish(&s, cx, pending);
    let review = s
        .slot
        .get()
        .unwrap()
        .snapshot()
        .plugins
        .review
        .clone()
        .unwrap();
    command(&s, cx, InstallAndEnable(review.request));
    publish(&s, cx, |p| p.find_by_id(ID).is_some());
    let installed = card(&s, cx);
    assert!(installed.approved && installed.enabled && installed.active);
    let signer = installed.signer.unwrap();
    assert_eq!(Some(signer.fingerprint), review.fingerprint);
    assert_eq!(signer.decision, KeyDecision::Seen);

    // Trusting the package for execution must not trust its publisher for future packages.
    command(&s, cx, Disable(installed.key));
    publish(&s, cx, |p| {
        p.find_by_id(ID).is_some_and(|c| c.approved && !c.enabled)
    });
    press_detail(&s, cx, 6);
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| c.active));
    assert_eq!(card(&s, cx).signer.unwrap().decision, KeyDecision::Seen);
    s.close(cx);
}
