//! Deterministic input against the same controls used by the desktop.
//! The registration probe counts callbacks separately from accepted requests.
use super::*;
use crate::live::test_session::Session;
use gpui::{EntityInputHandler, VisualTestContext};
use synra_ui::{
    ButtonStyle,
    palette::{Appearance, current},
};

#[derive(Default)]
struct Registration {
    pending: bool,
    callbacks: usize,
    submitted: usize,
}

impl Render for Registration {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = if self.pending {
            ButtonStyle::Disabled
        } else {
            ButtonStyle::Primary
        };
        current(cx)
            .button("register", "Register app", style)
            .on_click(cx.listener(|this, _, _, cx| {
                this.callbacks += 1;
                if !this.pending {
                    this.pending = true;
                    this.submitted += 1;
                    cx.notify();
                }
            }))
    }
}

#[gpui::test]
fn registration_during_a_delayed_reply(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| Registration::default());
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    for _ in 0..3 {
        visual.update(|w, cx| w.draw(cx).clear(cx));
        visual.simulate_click(
            gpui::point(gpui::px(12.), gpui::px(12.)),
            Default::default(),
        );
    }
    window
        .update(cx, |probe, _, cx| {
            println!(
                "BTN-01 clicks=3 callbacks={} requests={}",
                probe.callbacks, probe.submitted
            );
            assert_eq!(probe.submitted, 1);
            assert_eq!(
                probe.callbacks, 1,
                "disabled clicks must not reach the page"
            );
            probe.pending = false;
            cx.notify();
        })
        .unwrap();
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_click(
        gpui::point(gpui::px(12.), gpui::px(12.)),
        Default::default(),
    );
    window
        .update(cx, |probe, w, _| {
            assert_eq!(probe.submitted, 2, "explicit retry after failure");
            assert_eq!(probe.callbacks, 2);
            w.remove_window();
        })
        .unwrap();
}

#[gpui::test]
fn composition_survives_theme_and_stale_profile(cx: &mut TestAppContext) {
    let session = Session::open(cx, Page::Settings);
    let window = session.window;
    let field = window
        .update(cx, |view, w, cx| {
            view.edit_profile(Field::Name, w, cx);
            let field = view.settings.editor.as_ref().unwrap().field.clone();
            field.update(cx, |input, cx| {
                let end = input.text_length_utf16(w, cx).unwrap();
                input.replace_and_mark_text_in_range(Some(0..end), "shu", Some(3..3), w, cx);
            });
            field
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.update(|w, cx| {
        cx.set_global(Appearance::Light);
        w.draw(cx).clear(cx);
    });
    visual.simulate_keystrokes("enter");
    window
        .update(cx, |view, w, cx| {
            assert!(view.settings.saving.is_none());
            assert!(field.read(cx).composing());
            field.update(cx, |input, cx| {
                input.replace_text_in_range(None, "书房💻", w, cx);
            });
            let mut snapshot = view.live.snapshot.clone().unwrap();
            Arc::make_mut(&mut snapshot).local_name = "Other window".into();
            view.follow_profile(&snapshot, cx);
            assert_eq!(field.read(cx).valid_text(), Some("书房💻"));
            println!("INP-01 composition=kept saves=0 draft=kept");
        })
        .unwrap();
    session.close(cx);
}

#[gpui::test]
fn pairing_interrupts_a_search_composition_without_accepting(cx: &mut TestAppContext) {
    use crate::live::test_session::wait_for;
    use synra_host::{Host, HostConfig, Network, Pairing, PairingAction};
    let session = Session::open(cx, Page::Devices);
    let host = session.slot.get().unwrap();
    let peer = Host::start(HostConfig {
        directory: session.temp.path().join("peer"),
        display_name: Some("Peer".into()),
        network: Network::Loopback,
    })
    .unwrap();
    let local = host.snapshot().local_id;
    peer.discover_local(host).unwrap();
    wait_for(&peer, |s| s.nearby.contains(&local));
    let window = session.window;
    window
        .update(cx, |view, w, cx| {
            w.activate_window();
            view.open_palette(w, cx);
            view.palette
                .as_ref()
                .unwrap()
                .field
                .update(cx, |field, cx| {
                    field.replace_and_mark_text_in_range(None, "sh", Some(2..2), w, cx);
                });
        })
        .unwrap();
    cx.run_until_parked();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.update(|w, cx| {
        w.draw(cx).clear(cx);
        w.dispatch_keystroke(gpui::Keystroke::parse("enter").unwrap(), cx);
    });
    peer.pairing(PairingAction::Start(local)).unwrap();
    let snapshot = wait_for(host, |s| matches!(s.pairing, Some(Pairing::Incoming(_))));
    let prompt = snapshot.prompt().unwrap();
    window
        .update(cx, |view, _, cx| {
            assert!(view.palette.is_some());
            view.live.snapshot = Some(snapshot);
            cx.notify();
        })
        .unwrap();
    visual.update(|w, cx| {
        w.draw(cx).clear(cx);
        w.dispatch_event(
            gpui::PlatformInput::KeyUp(gpui::KeyUpEvent {
                keystroke: gpui::Keystroke::parse("enter").unwrap(),
            }),
            cx,
        );
    });
    visual.simulate_keystrokes("enter escape tab");
    let first = visual.update(|w, cx| w.focused(cx).unwrap());
    visual.simulate_keystrokes("shift-tab");
    window
        .update(cx, |view, w, _| {
            assert!(view.palette.is_none());
            assert!(view.live.incoming.is_some());
            assert!(!first.is_focused(w));
            assert!(!view.command_pending());
            assert_eq!(host.snapshot().prompt(), Some(prompt));
            println!("MIX-01 search=closed pairing=pending commands=0");
        })
        .unwrap();
    visual.simulate_keystrokes("tab");
    visual.update(|w, _| assert!(first.is_focused(w)));
    peer.shutdown(std::time::Duration::from_secs(3)).unwrap();
    session.close(cx);
}

#[gpui::test]
fn incoming_pairing_owns_focus_when_an_older_dialog_closes(cx: &mut TestAppContext) {
    use crate::live::test_session::wait_for;
    use synra_host::{Host, HostConfig, Network, PairingAction};
    let session = Session::open(cx, Page::Settings);
    let window = session.window;
    let host = session.slot.get().unwrap();
    let peer = Host::start(HostConfig {
        directory: session.temp.path().join("new-peer"),
        display_name: Some("New peer".into()),
        network: Network::Loopback,
    })
    .unwrap();
    let local = host.snapshot().local_id;
    peer.discover_local(host).unwrap();
    wait_for(&peer, |s| s.nearby.contains(&local));
    host.diagnostics().mark_home_ready();
    window
        .update(cx, |view, w, cx| {
            w.activate_window();
            view.open_diagnostics(w, cx);
        })
        .unwrap();
    cx.run_until_parked();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_keystrokes("ctrl-enter");
    visual.update(|w, cx| w.draw(cx).clear(cx));
    peer.pairing(PairingAction::Start(local)).unwrap();
    let pending = wait_for(host, |s| s.prompt().is_some());
    let prompt = pending.prompt().unwrap();
    window
        .update(cx, |view, w, cx| {
            assert!(
                view.settings
                    .event
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .close
                    .is_focused(w)
            );
            view.live.snapshot = Some(pending);
            cx.notify();
        })
        .unwrap();
    visual.update(|w, cx| w.draw(cx).clear(cx));
    let neutral = visual.update(|w, cx| w.focused(cx).unwrap());
    window
        .update(cx, |view, w, cx| {
            assert!(view.live.incoming.is_some());
            assert!(
                !view
                    .settings
                    .event
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .close
                    .is_focused(w)
            );
            view.close_diagnostics(w, cx);
        })
        .unwrap();
    visual.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(neutral.is_focused(w));
        crate::smoke::press_key(w, cx, "enter");
    });
    assert_eq!(host.snapshot().prompt(), Some(prompt));
    host.pairing(PairingAction::Decline(prompt)).unwrap();
    let cleared = wait_for(host, |s| s.prompt().is_none());
    window
        .update(cx, |view, _, cx| {
            assert!(!view.command_pending());
            view.live.snapshot = Some(cleared);
            cx.notify();
        })
        .unwrap();
    visual.update(|w, cx| w.draw(cx).clear(cx));
    window
        .update(cx, |view, w, _| {
            assert!(view.settings_focus.is_focused(w));
            println!("DLG-01 old-dialog=closed pairing=neutral restored=settings");
        })
        .unwrap();
    peer.shutdown(std::time::Duration::from_secs(3)).unwrap();
    session.close(cx);
}
