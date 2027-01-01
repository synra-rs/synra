//! Drive a real catalog and hold snapshots until after GPUI handles the reply.
use super::*;
use gpui::VisualTestContext;
use synra_host::{PluginAction::*, PluginLibrary, RequestId};

#[cfg(debug_assertions)]
mod keyboard;
mod registry;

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
    command(&s, cx, InstallAndEnable(old));
    s.window
        .read_with(cx, |v, _| {
            assert!(!v.plugins.busy() && v.plugins.error.is_none())
        })
        .unwrap();

    let occupied = s.temp.path().join("plugins/acme+note");
    std::fs::create_dir_all(&occupied).unwrap();
    command(&s, cx, InstallAndEnable(retry));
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
    command(&s, cx, InstallAndEnable(third));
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
            assert!(card.key.id.as_str() == ID && card.approved && card.enabled && card.active);
        })
        .unwrap();
    s.close(cx);
}

#[gpui::test]
fn upgrade_cancel_and_conflict_keep_the_installed_version_retryable(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    let first = review(&s, cx, "1.0.0");
    command(&s, cx, InstallAndEnable(first));
    publish(&s, cx, |p| p.review.is_none() && p.find_by_id(ID).is_some());
    command(&s, cx, Disable(card(&s, cx).key));
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| !c.enabled));
    let old = |p: &PluginLibrary| {
        p.review.is_none() && p.find_by_id(ID).is_some_and(|c| c.version == "1.0.0")
    };
    review(&s, cx, "2.0.0");
    escape(&s, cx);
    publish(&s, cx, old);

    let blocked = review(&s, cx, "2.0.0");
    let backup = s.temp.path().join(".install-staging/previous-@acme_note");
    std::fs::create_dir_all(&backup).unwrap();
    command(&s, cx, InstallAndEnable(blocked));
    publish(&s, cx, old);
    s.window
        .read_with(cx, |v, _| assert!(v.plugins.error.is_some()))
        .unwrap();
    std::fs::remove_dir(backup).unwrap();
    let next = review(&s, cx, "2.0.0");
    command(&s, cx, InstallAndEnable(next));
    publish(&s, cx, |p| {
        p.review.is_none()
            && p.find_by_id(ID)
                .is_some_and(|c| c.version == "2.0.0" && c.approved && c.enabled && c.active)
    });
    s.close(cx);
}

fn card(s: &Session, cx: &TestAppContext) -> synra_host::PluginCard {
    s.window
        .read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .find_by_id(ID)
                .unwrap()
                .clone()
        })
        .unwrap()
}

fn press_detail(s: &Session, cx: &mut TestAppContext, tabs: usize) {
    s.window
        .update(cx, |v, w, cx| v.installed.list.focus(w, cx))
        .unwrap();
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    for name in std::iter::repeat_n("tab", tabs).chain(["enter"]) {
        visual.update(|w, cx| {
            w.draw(cx).clear(cx);
            crate::smoke::press_key(w, cx, name);
        });
    }
    cx.run_until_parked();
}

#[gpui::test]
fn one_install_decision_also_works_without_grants_and_failed_start_can_be_retried(
    cx: &mut TestAppContext,
) {
    let s = Session::open(cx, Page::Plugins);
    let request = review(&s, cx, "1.0.0");
    command(&s, cx, InstallAndEnable(request));
    publish(&s, cx, |p| p.review.is_none() && p.find_by_id(ID).is_some());

    let first = card(&s, cx);
    assert!(first.approved && first.enabled && first.active);
    command(&s, cx, Revoke(first.key));
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| !c.approved));
    // Reauthorizing may be cancelled. Saving should also start the plugin.
    press_detail(&s, cx, 1);
    escape(&s, cx);
    assert!(!card(&s, cx).approved);
    press_detail(&s, cx, 1);
    press_detail(&s, cx, 2);
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| c.active));
    command(&s, cx, Disable(card(&s, cx).key));
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| !c.enabled));
    let artifact = card(&s, cx).directory.join("plugin.wasm");
    let bytes = std::fs::read(&artifact).unwrap();
    std::fs::write(&artifact, b"corrupt fixture").unwrap();
    press_detail(&s, cx, 1);
    publish(&s, cx, |p| {
        p.find_by_id(ID).is_some_and(|c| c.failure.is_some())
    });
    let failed = card(&s, cx);
    assert!(!failed.enabled && !failed.active && failed.approved);

    std::fs::write(&artifact, bytes).unwrap();
    press_detail(&s, cx, 1);
    publish(&s, cx, |p| {
        p.find_by_id(ID)
            .is_some_and(|c| c.active && c.failure.is_none())
    });
    let active = card(&s, cx);
    // A delayed disable for an old revision must leave the active instance alone.
    command(&s, cx, Disable(failed.key));
    s.window
        .read_with(cx, |v, _| assert!(v.plugins.error.is_some()))
        .unwrap();
    assert!(
        s.slot
            .get()
            .unwrap()
            .snapshot()
            .plugins
            .find_by_id(ID)
            .unwrap()
            .active
    );
    request_disable(&s, cx);
    escape(&s, cx);
    assert_eq!(card(&s, cx).key, active.key);
    request_disable(&s, cx);
    press_detail(&s, cx, 2);
    publish(&s, cx, |p| {
        p.find_by_id(ID)
            .is_some_and(|c| c.approved && !c.enabled && !c.active)
    });
    s.close(cx);
}

fn request_disable(s: &Session, cx: &mut TestAppContext) {
    press_detail(s, cx, 1);
    let mut visual = VisualTestContext::from_window(s.window.into(), cx);
    for key in ["down", "down", "down", "down", "enter"] {
        visual.update(|w, cx| {
            w.draw(cx).clear(cx);
            crate::smoke::press_key(w, cx, key);
        });
    }
    cx.run_until_parked();
    s.window
        .read_with(cx, |v, _| {
            assert!(matches!(v.plugins.confirm, Some(Disable(_))))
        })
        .unwrap();
}
