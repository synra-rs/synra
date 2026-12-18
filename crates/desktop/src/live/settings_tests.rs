//! Settings navigation with a real, isolated profile and deterministic GPUI input.
use super::*;
use crate::{
    model::search::{Section, Target},
    workspace::{Field, Page},
};
use gpui::{EntityInputHandler, Focusable, TestAppContext, VisualTestContext};
use std::time::{Duration, Instant};
use synra_host::{Catalog, HostConfig, Network};

struct Session {
    window: gpui::WindowHandle<Workspace>,
    slot: Arc<HostSlot>,
    _temp: tempfile::TempDir,
}

impl Session {
    fn open(cx: &mut TestAppContext) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let config = HostConfig {
            directory: temp.path().into(),
            network: Network::Loopback,
            display_name: None,
        };
        let slot = Arc::new(HostSlot::default());
        crate::source::reserve(&config, &slot).unwrap();
        drop(slot.start(Default::default()).unwrap());
        let host = slot.get().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !host.snapshot().plugins.ready {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let window =
            cx.add_window(|w, cx| Workspace::new(Source::Local(Catalog::Sample(2)), w, cx));
        cx.run_until_parked();
        window
            .update(cx, |view, w, cx| {
                view.source = Source::Live(config, slot.clone());
                view.live.snapshot = Some(host.snapshot());
                view.navigate(Page::Settings, w, cx);
            })
            .unwrap();
        Self {
            window,
            slot,
            _temp: temp,
        }
    }

    fn close(self, cx: &mut TestAppContext) {
        self.window.update(cx, |_, w, _| w.remove_window()).unwrap();
        cx.run_until_parked();
        self.slot.shutdown().unwrap();
    }
}

#[gpui::test]
fn escape_preserves_drafts_and_repeated_navigation_keeps_the_first_target(cx: &mut TestAppContext) {
    let session = Session::open(cx);
    let window = session.window;
    for (section, value) in [
        (Section::Name, "Desk"),
        (Section::Retention, "33"),
        (Section::Updates, "https://example.org"),
    ] {
        let field = window
            .update(cx, |view, w, cx| {
                view.follow_target(Target::Setting(section), w, cx);
                let field = if section == Section::Updates {
                    view.edit_sources(w, cx);
                    view.settings.source_edit().unwrap().field.clone()
                } else {
                    view.settings.editor.as_ref().unwrap().field.clone()
                };
                field.update(cx, |field, cx| {
                    field.replace_text_in_range(None, value, w, cx)
                });
                field
            })
            .unwrap();
        cx.run_until_parked();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.simulate_keystrokes("escape ctrl-1 ctrl-k");
        window
            .update(cx, |view, _, cx| {
                assert_eq!(
                    view.settings.destination,
                    Some(Target::Page(Page::Settings))
                );
                assert!(view.palette.is_none());
                assert_eq!(field.read(cx).valid_text(), Some(value));
            })
            .unwrap();
        visual.simulate_keystrokes("escape");
        window
            .update(cx, |view, w, cx| {
                assert!(view.settings.destination.is_none());
                assert!(field.focus_handle(cx).is_focused(w));
                assert_eq!(field.read(cx).valid_text(), Some(value));
                view.follow_target(Target::Setting(Section::Publishers), w, cx);
                view.discard_draft(w, cx);
                assert_eq!(view.settings.publishers, Some(0));
                assert!(view.settings.editor.is_none() && view.settings.source_edit().is_none());
            })
            .unwrap();
    }
    session.close(cx);
}

#[gpui::test]
fn a_failed_rename_preserves_the_target_until_the_user_decides(cx: &mut TestAppContext) {
    let session = Session::open(cx);
    let window = session.window;
    let target = Target::Setting(Section::Updates);
    window
        .update(cx, |view, w, cx| {
            view.edit_profile(Field::Name, w, cx);
            let edit = view.settings.editor.as_ref().unwrap();
            edit.field.update(cx, |field, cx| {
                field.replace_text_in_range(None, "My draft", w, cx)
            });
            session
                .slot
                .get()
                .unwrap()
                .rename(&edit.baseline, "Other window")
                .unwrap();
            view.follow_target(target.clone(), w, cx);
            view.save_draft(w, cx);
            assert!(view.settings.saving.is_some());
        })
        .unwrap();
    cx.run_until_parked();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_keystrokes("ctrl-3");
    window
        .update(cx, |view, w, cx| {
            assert!(view.settings.saving.is_none() && view.settings.error.is_some());
            assert_eq!(view.settings.destination, Some(target));
            let edit = view.settings.editor.as_ref().unwrap();
            assert_eq!(edit.field.read(cx).valid_text(), Some("My draft"));
            view.discard_draft(w, cx);
            assert!(view.settings.updates.is_some());
            assert!(view.settings.editor.is_none());
        })
        .unwrap();
    session.close(cx);
}

#[gpui::test]
fn a_corrected_source_saves_before_following_the_pending_section(cx: &mut TestAppContext) {
    let session = Session::open(cx);
    let window = session.window;
    let target = Target::Setting(Section::Name);
    let field = window
        .update(cx, |view, w, cx| {
            view.open_updates(w, cx);
            view.edit_sources(w, cx);
            let field = view.settings.source_edit().unwrap().field.clone();
            field.update(cx, |field, cx| {
                field.replace_text_in_range(None, "http://example.org", w, cx)
            });
            view.follow_target(target.clone(), w, cx);
            view.save_draft(w, cx);
            assert!(view.settings.error.is_some() && view.settings.saving.is_none());
            assert_eq!(view.settings.destination, Some(target.clone()));
            field
        })
        .unwrap();
    cx.run_until_parked();
    let url = "https://example.org";
    window
        .update(cx, |view, w, cx| {
            field.update(cx, |field, cx| {
                field.replace_text_in_range(Some(0..4096), url, w, cx)
            });
            view.save_draft(w, cx);
            assert!(view.settings.saving.is_some());
            view.navigate(Page::Devices, w, cx);
            assert_eq!(view.settings.destination, Some(target));
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, w, cx| {
            assert!(view.settings.destination.is_none() && view.settings.saving.is_none());
            assert!(view.settings.error.is_none() && view.settings.updates.is_none());
            let edit = view.settings.editor.as_ref().unwrap();
            assert!(edit.kind == Field::Name && edit.field.focus_handle(cx).is_focused(w));
        })
        .unwrap();
    let host = session.slot.get().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.snapshot().plugins.sources.text() != Some(url) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    session.close(cx);
}
