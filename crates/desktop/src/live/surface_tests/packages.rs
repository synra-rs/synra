//! Drive a real catalog and hold snapshots until after GPUI handles the reply.
use super::*;
use gpui::VisualTestContext;
use synra_host::{PluginAction::*, PluginLibrary, RequestId};

const ID: &str = "@acme/note";

fn publish(s: &Session, cx: &mut TestAppContext, ready: impl Fn(&PluginLibrary) -> bool) {
    cx.run_until_parked();
    let snapshot = poll(|| {
        let next = s.slot.get().unwrap().snapshot();
        ready(&next.plugins).then_some(next)
    });
    s.window
        .update(cx, |view, _, cx| view.apply_snapshot(snapshot, cx))
        .unwrap();
    cx.run_until_parked();
}

fn command(s: &Session, cx: &mut TestAppContext, action: PluginAction) {
    s.window
        .update(cx, |view, _, cx| view.plugin_command(action, cx))
        .unwrap();
    cx.run_until_parked();
}

fn review(s: &Session, cx: &mut TestAppContext, version: &str) -> RequestId {
    let path = synra_host::plugin_fixture(s.temp.path(), ID, version, &[]).unwrap();
    command(s, cx, Review(path));
    publish(s, cx, |p| {
        p.review.as_ref().is_some_and(|r| r.version == version)
    });
    s.window
        .read_with(cx, |v, _| {
            let review = v
                .live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .review
                .as_ref()
                .unwrap();
            assert!(review.fingerprint.is_none() && review.capabilities.is_empty());
            review.request
        })
        .unwrap()
}

fn escape(s: &Session, cx: &mut TestAppContext) {
    s.window.update(cx, |v, w, cx| v.focus_page(w, cx)).unwrap();
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_keystrokes("escape");
    cx.run_until_parked();
}

#[gpui::test]
fn escape_discards_only_the_displayed_review_and_failure_preserves_search(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    s.window
        .update(cx, |v, w, cx| {
            v.installed
                .field
                .update(cx, |input, cx| input.reset_entry("keep", cx));
            v.open_discovery(w, cx);
        })
        .unwrap();
    let old = review(&s, cx, "1.0.0");
    escape(&s, cx);
    publish(&s, cx, |p| p.review.is_none() && p.installed.is_empty());
    let retry = review(&s, cx, "1.0.0");
    assert_ne!(old, retry);
    command(&s, cx, Install(old));
    s.window
        .read_with(cx, |v, _| {
            assert!(!v.plugins.busy() && v.plugins.error.is_none())
        })
        .unwrap();

    let occupied = s.temp.path().join("plugins/acme+note");
    std::fs::create_dir_all(&occupied).unwrap();
    command(&s, cx, Install(retry));
    publish(&s, cx, |p| p.review.is_none());
    s.window
        .read_with(cx, |v, cx| {
            assert!(v.plugins.discovering());
            assert_eq!(v.installed.field.read(cx).valid_text(), Some("keep"));
            let message = v.plugins.error.as_ref().unwrap();
            assert!(!message.contains(&s.temp.path().display().to_string()));
        })
        .unwrap();
    std::fs::remove_dir(occupied).unwrap();

    let third = review(&s, cx, "1.0.0");
    command(&s, cx, Install(third));
    s.window
        .read_with(cx, |v, _| {
            assert!(v.plugins.busy() && v.plugins.discovering());
        })
        .unwrap();
    command(&s, cx, Discard(third));
    publish(&s, cx, |p| p.review.is_none() && p.find_by_id(ID).is_some());
    s.window
        .read_with(cx, |v, cx| {
            assert!(!v.plugins.busy() && !v.plugins.discovering());
            assert!(v.plugins.error.is_none());
            assert_eq!(v.installed.field.read(cx).valid_text(), Some(""));
            let card = v
                .installed
                .index
                .current(&v.live.snapshot.as_ref().unwrap().plugins)
                .unwrap();
            assert!(card.key.id.as_str() == ID && !card.approved && !card.enabled);
        })
        .unwrap();
    s.close(cx);
}

#[gpui::test]
fn upgrade_cancel_and_conflict_keep_the_installed_version_retryable(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    let first = review(&s, cx, "1.0.0");
    command(&s, cx, Install(first));
    publish(&s, cx, |p| p.review.is_none() && p.find_by_id(ID).is_some());
    let old = |p: &PluginLibrary| {
        p.review.is_none() && p.find_by_id(ID).is_some_and(|c| c.version == "1.0.0")
    };
    review(&s, cx, "2.0.0");
    escape(&s, cx);
    publish(&s, cx, old);

    let blocked = review(&s, cx, "2.0.0");
    let backup = s.temp.path().join(".install-staging/previous-@acme_note");
    std::fs::create_dir_all(&backup).unwrap();
    command(&s, cx, Install(blocked));
    publish(&s, cx, old);
    s.window
        .read_with(cx, |v, _| assert!(v.plugins.error.is_some()))
        .unwrap();
    std::fs::remove_dir(backup).unwrap();
    let next = review(&s, cx, "2.0.0");
    command(&s, cx, Install(next));
    publish(&s, cx, |p| {
        p.review.is_none()
            && p.find_by_id(ID)
                .is_some_and(|c| c.version == "2.0.0" && !c.approved && !c.enabled)
    });
    s.close(cx);
}
