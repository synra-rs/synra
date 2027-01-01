use super::{
    Gallery,
    scenario::{Case, Command, Modal},
};
use gpui::{
    AnyView, Context, Entity, EntityInputHandler, Focusable, KeyUpEvent, Keystroke, Modifiers,
    PlatformInput, TestAppContext, VisualTestContext, Window, prelude::*,
};
use synra_ui::palette::Appearance;

struct Harness {
    visual: VisualTestContext,
    view: Entity<Gallery>,
}

impl Harness {
    fn new(case: Case, cx: &mut TestAppContext) -> Self {
        #[cfg(feature = "base")]
        cx.update(gpui_base::init);
        let mut entity = None;
        let window = cx.add_window(|w, cx| {
            let gallery = cx.new(|cx| Gallery::for_case(case, w, cx));
            entity = Some(gallery.clone());
            #[cfg(feature = "base")]
            let gallery = cx.new(|cx| gpui_base::Root::new(gallery, w, cx));
            Shell(gallery.into())
        });
        let mut harness = Self {
            view: entity.unwrap(),
            visual: VisualTestContext::from_window(window.into(), cx),
        };
        harness.draw();
        harness
    }
    fn draw(&mut self) {
        self.visual.update(|w, cx| w.draw(cx).clear(cx));
    }
    fn edit<T>(
        &mut self,
        f: impl FnOnce(&mut Gallery, &mut Window, &mut Context<Gallery>) -> T,
    ) -> T {
        self.visual
            .update(|w, cx| self.view.update(cx, |v, cx| f(v, w, cx)))
    }
    fn command(&mut self, cmd: Command) {
        self.edit(|v, w, cx| v.execute(cmd, w, cx));
        self.draw();
    }
    fn phase(&mut self, name: &'static str, down: bool) {
        self.visual.update(|w, cx| {
            let keystroke = Keystroke::parse(name).unwrap();
            if down {
                w.dispatch_keystroke(keystroke, cx);
            } else {
                w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
            }
        });
        self.draw();
    }
    fn key(&mut self, name: &'static str) {
        self.phase(name, true);
        self.phase(name, false);
    }
    fn focus(&mut self) -> &'static str {
        self.edit(|v, w, cx| v.focus_name(w, cx))
    }
    fn finish(mut self) {
        self.edit(|v, w, cx| {
            println!(
                "{} focus={} callbacks={} requests={:?} approvals={}",
                v.state.case.label(),
                v.focus_name(w, cx),
                v.state.callbacks,
                v.state.requests,
                v.state.approvals
            );
            w.remove_window();
        });
    }
}
struct Shell(AnyView);
impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

#[gpui::test]
fn btn_01(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Button, cx);
    let bounds = h.visual.debug_bounds("submit-hit").unwrap();
    let point = gpui::point(bounds.left() + gpui::px(10.), bounds.center().y);
    for _ in 0..3 {
        h.visual.simulate_click(point, Modifiers::default());
        h.draw();
    }
    h.edit(|v, _, _| assert_eq!(v.state.pending, Some(1)));
    h.key("enter");
    h.edit(|v, _, _| assert_eq!((v.state.callbacks, v.state.requests.len()), (1, 1)));
    h.command(Command::Fail);
    h.visual.simulate_click(point, Modifiers::default());
    h.draw();
    h.command(Command::Late);
    h.edit(|v, _, _| assert_eq!(v.state.pending, Some(2)));
    h.command(Command::Revoke);
    h.key("enter");
    h.edit(|v, _, _| assert_eq!(v.state.requests.len(), 2));
    h.finish();
}

#[gpui::test]
fn sel_01(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Select, cx);
    h.key("enter");
    h.key("down");
    h.command(Command::Reorder);
    h.edit(|v, _, _| assert_eq!(v.state.preview, Some('B')));
    h.command(Command::Offline);
    h.key("enter");
    h.key("escape");
    h.edit(|v, _, _| {
        assert_eq!(v.state.selected, 'A');
        assert!(!v.state.open);
        assert!(v.state.requests.is_empty());
    });
    h.finish();
}

#[gpui::test]
fn dlg_01(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Dialog, cx);
    h.command(Command::Pair);
    h.command(Command::CloseSearch);
    h.key("tab");
    assert_eq!(h.focus(), "cancel");
    h.key("shift-tab");
    assert_eq!(h.focus(), "confirm");
    h.key("escape");
    h.edit(|v, _, _| {
        assert_eq!(v.state.modal, None);
        assert_eq!(v.state.approvals, 0);
    });
    assert_eq!(h.focus(), "editor");
    h.finish();
}

#[gpui::test]
fn inp_01(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Input, cx);
    h.edit(|v, w, cx| {
        v.editor.update(cx, |e, cx| {
            e.replace_and_mark_text_in_range(Some(0..4), "shu", Some(3..3), w, cx)
        });
        cx.set_global(Appearance::Light);
        cx.notify();
    });
    h.draw();
    h.edit(|v, _, cx| assert!(v.draft(cx).is_none()));
    h.key("enter");
    h.edit(|v, w, cx| {
        assert!(v.state.requests.is_empty());
        v.editor.update(cx, |e, cx| {
            e.replace_text_in_range(Some(0..3), "书房🖥", w, cx);
            e.unmark_text(w, cx);
        });
    });
    h.key("enter");
    h.edit(|v, w, cx| v.submit.focus(w, cx));
    h.command(Command::Snapshot);
    h.edit(|v, _, cx| {
        assert_eq!(v.draft(cx).as_deref(), Some("书房🖥"));
        assert_eq!(v.state.saved, "书房🖥");
        v.state.publish(3, "newer", Some("typing"));
        assert_eq!(v.state.saved, "书房🖥");
        v.state.publish(3, "newer", Some("书房🖥"));
        assert_eq!(v.state.saved, "newer");
        assert_eq!(v.state.requests.len(), 1);
    });
    h.finish();
}

#[gpui::test]
fn mix_01(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Mixed, cx);
    h.key("enter");
    h.edit(|v, w, cx| {
        assert!(v.state.open);
        v.editor.focus_handle(cx).focus(w, cx);
        v.editor.update(cx, |e, cx| {
            e.replace_and_mark_text_in_range(Some(0..4), "shu", Some(3..3), w, cx)
        });
    });
    h.command(Command::Reorder);
    h.command(Command::Offline);
    h.phase("enter", true);
    h.command(Command::Pair);
    h.phase("enter", false);
    h.edit(|v, _, _| assert_eq!(v.state.modal, Some(Modal::Pair)));
    h.key("escape");
    h.edit(|v, _, _| {
        assert!(v.state.disabled());
        assert_eq!(v.state.selected, 'B');
        assert!(v.state.requests.is_empty());
        assert_eq!(v.state.approvals, 0);
    });
    h.finish();
}

#[gpui::test]
fn pending_key_cannot_cross_a_disabled_frame(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Button, cx);
    h.phase("enter", true);
    h.command(Command::Register);
    h.command(Command::Timeout);
    h.phase("enter", false);
    h.edit(|v, _, _| assert_eq!(v.state.requests.len(), 1));
    h.finish();
}
#[gpui::test]
fn pair_never_accepts_neutral_enter(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Dialog, cx);
    h.command(Command::Pair);
    h.key("enter");
    h.edit(|v, _, _| {
        assert_eq!(v.state.approvals, 0);
        assert_eq!(v.state.modal, Some(Modal::Pair));
    });
    h.finish();
}

#[gpui::test]
fn select_commits_by_id_after_reordering(cx: &mut TestAppContext) {
    let mut h = Harness::new(Case::Select, cx);
    h.key("enter");
    h.key("down");
    h.command(Command::Reorder);
    h.key("enter");
    h.edit(|v, _, _| assert_eq!(v.state.selected, 'B'));
    h.finish();
}
