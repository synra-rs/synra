use crate::{
    controls::{self, Editor},
    scenario::{Case, Command, Scenario},
};
use gpui::{prelude::*, *};

pub struct Gallery {
    pub state: Scenario,
    pub editor: Entity<Editor>,
    pub trigger: FocusHandle,
    pub list: FocusHandle,
    pub neutral: FocusHandle,
    pub reject: FocusHandle,
    pub accept: FocusHandle,
    pub submit: FocusHandle,
    pub english: bool,
    pub show_tools: bool,
    _blur: Subscription,
}

impl Gallery {
    pub fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::for_case(Case::Button, w, cx)
    }

    pub fn for_case(case: Case, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = controls::editor(w, cx);
        let blur = cx.on_blur(&editor.focus_handle(cx), w, |this: &mut Self, w, cx| {
            if this.state.case == Case::Input && this.state.modal.is_none() {
                this.execute(Command::Save, w, cx);
            }
        });
        let gallery = Self {
            state: Scenario::new(case),
            editor,
            trigger: cx.focus_handle(),
            list: cx.focus_handle(),
            neutral: cx.focus_handle(),
            reject: cx.focus_handle(),
            accept: cx.focus_handle(),
            submit: cx.focus_handle(),
            english: false,
            show_tools: false,
            _blur: blur,
        };
        gallery.focus_start(w, cx);
        gallery
    }

    fn focus_start(&self, w: &mut Window, cx: &mut App) {
        if self.state.modal.is_some() {
            self.neutral.focus(w, cx);
        } else {
            match self.state.case {
                Case::Input | Case::Dialog => self.editor.focus_handle(cx).focus(w, cx),
                Case::Select | Case::Mixed => self.trigger.focus(w, cx),
                Case::Button => self.submit.focus(w, cx),
            }
        }
    }

    pub fn tr(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.english { en } else { zh }
    }

    #[cfg(feature = "base")]
    pub fn open(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.state.open != open && self.state.modal.is_none() {
            self.execute(Command::Toggle, w, cx);
        }
    }

    pub fn execute(&mut self, cmd: Command, w: &mut Window, cx: &mut Context<Self>) {
        let before = (self.state.modal, self.state.open);
        self.state.apply(cmd, self.draft(cx));
        if before.0 != self.state.modal {
            self.focus_start(w, cx);
        } else if before.1 != self.state.open {
            if self.state.open {
                self.list.focus(w, cx);
            } else {
                self.trigger.focus(w, cx);
            }
        }
        cx.notify();
    }

    pub fn focus_name(&self, w: &Window, cx: &App) -> &'static str {
        for (id, h) in [
            ("submit", &self.submit),
            ("trigger", &self.trigger),
            ("list", &self.list),
            ("modal", &self.neutral),
            ("cancel", &self.reject),
            ("confirm", &self.accept),
            ("editor", &self.editor.focus_handle(cx)),
        ] {
            if h.is_focused(w) {
                return id;
            }
        }
        "other"
    }

    pub fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "enter" | "escape" | "tab" | "up" | "down" | "space") {
            return;
        }
        self.state
            .record(format!("{} ↓ {key}", self.focus_name(w, cx)));
        cx.notify();
        if self.state.modal.is_some() {
            #[cfg(not(feature = "base"))]
            match key {
                "tab" => synra_ui::overlay::cycle_focus(
                    &[&self.reject, &self.accept],
                    event.keystroke.modifiers.shift,
                    w,
                    cx,
                ),
                "escape" => self.execute(Command::Reject, w, cx),
                _ => return,
            }
            #[cfg(feature = "base")]
            return;
        } else if self.editor.focus_handle(cx).is_focused(w) && self.draft(cx).is_none() {
            return;
        } else if self.state.open {
            match key {
                "down" | "up" => self.state.step(key == "up"),
                "enter" => {
                    if let Some(id) = self.state.preview {
                        self.execute(Command::Pick(id), w, cx);
                    }
                }
                "escape" => self.execute(Command::Toggle, w, cx),
                _ => return,
            }
        } else if key == "enter"
            && self.state.case == Case::Input
            && self.editor.focus_handle(cx).is_focused(w)
            && self.draft(cx).is_some()
        {
            self.execute(Command::Save, w, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        w.prevent_default();
    }
}
