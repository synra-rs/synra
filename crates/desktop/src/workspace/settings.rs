//! Edits stay local until the user commits the name they actually saw.
use super::{Page, Source, Workspace};
use crate::diagnostics::Diagnostics;
use crate::model::search::Target;
use gpui::{App, Context, Entity, Focusable, Subscription, Task, Window, prelude::*};
use synra_host::{Host, Snapshot};
use synra_ui::TextField;

#[derive(Default)]
pub(crate) struct Settings {
    #[cfg(windows)]
    pub system: bool,
    pub updates: Option<super::updates::Updates>,
    pub publishers: Option<usize>,
    pub diagnostics: Option<Entity<Diagnostics>>,
    pub editor: Option<NameEditor>,
    pub destination: Option<Target>,
    pub error: Option<String>,
    pub saving: Option<Task<()>>,
}

pub(crate) struct NameEditor {
    pub baseline: String,
    pub field: Entity<TextField>,
    _observation: Subscription,
}

impl NameEditor {
    fn new(name: &str, cx: &mut Context<Workspace>) -> Self {
        let lang = crate::language::language(cx);
        let field = cx.new(|cx| {
            TextField::edit(
                lang.text("本机名称", "Device name"),
                Host::NAME_BYTES,
                name,
                cx,
            )
        });
        let observation = cx.observe(&field, |_, _, cx| cx.notify());
        Self {
            baseline: name.into(),
            field,
            _observation: observation,
        }
    }

    pub fn dirty(&self, cx: &App) -> bool {
        self.field.read(cx).draft() != Some(self.baseline.as_str())
    }
}

impl Settings {
    pub fn composing(&self, cx: &App) -> bool {
        self.source_edit()
            .is_some_and(|e| e.field.read(cx).composing())
            || self
                .diagnostics
                .as_ref()
                .is_some_and(|log| log.read(cx).composing(cx))
            || self
                .editor
                .as_ref()
                .is_some_and(|e| e.field.read(cx).composing())
    }
}

impl Workspace {
    pub(crate) fn publisher_page(
        &mut self,
        page: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Settings
            || self.settings.editor.is_some()
            || self.settings.diagnostics.is_some()
        {
            return;
        }
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.settings.publishers = page;
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(crate) fn back_from_publishers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.plugins.confirm.as_ref().and(self.settings.publishers);
        self.publisher_page(target, window, cx);
    }

    pub(crate) fn open_diagnostics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.editor.is_some() || self.page != Page::Settings {
            return;
        }
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(host) = slot.get() else { return };
        let log = self
            .settings
            .diagnostics
            .get_or_insert_with(|| cx.new(|cx| Diagnostics::new(host.diagnostics(), cx)));
        log.read(cx).search.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    #[cfg(windows)]
    pub(crate) fn show_diagnostics(&self, visible: bool, cx: &mut Context<Self>) {
        if let Some(log) = &self.settings.diagnostics {
            log.update(cx, |panel, cx| panel.set_visible(visible, cx));
        }
    }

    pub(crate) fn close_diagnostics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.diagnostics = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(crate) fn edit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.live.snapshot.as_deref() else {
            return;
        };
        if snapshot.name_overridden || self.settings.saving.is_some() {
            return;
        }
        let editor = NameEditor::new(&snapshot.local_name, cx);
        editor.field.focus_handle(cx).focus(window, cx);
        self.settings.editor = Some(editor);
        self.settings.destination = None;
        self.settings.error = None;
        cx.notify();
    }

    pub(crate) fn follow_name(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.settings.editor
            && editor.baseline != snapshot.local_name
            && self.settings.saving.is_none()
            && !editor.dirty(cx)
        {
            editor.baseline.clone_from(&snapshot.local_name);
            editor
                .field
                .update(cx, |field, cx| field.reset_entry(&snapshot.local_name, cx));
            self.settings.error = None;
            self.settings.destination = None;
        }
    }

    pub(super) fn leave_settings(&mut self, target: Target, cx: &mut Context<Self>) -> bool {
        if self.settings.saving.is_some() {
            return false;
        }
        if self.settings.editor.as_ref().is_some_and(|e| e.dirty(cx))
            || self.settings.source_edit().is_some_and(|e| e.dirty(cx))
        {
            self.settings.destination = Some(target);
            cx.notify();
            return false;
        }
        self.settings = Settings::default();
        true
    }

    pub(crate) fn continue_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.destination = None;
        if let Some(edit) = self.settings.source_edit() {
            edit.field.focus_handle(cx).focus(window, cx);
        }
        if let Some(edit) = &self.settings.editor {
            edit.field.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn discard_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.saving.is_some() {
            return;
        }
        let destination = self.settings.destination.take();
        self.settings = Settings::default();
        if let Some(target) = destination {
            self.follow_target(target, window, cx);
        } else {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn save_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(editor) = &self.settings.editor else {
            return;
        };
        let Some(name) = editor.field.read(cx).draft() else {
            return;
        };
        if self.settings.saving.is_some()
            || !editor.dirty(cx)
            || !self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| !s.name_overridden && s.local_name == editor.baseline)
        {
            return;
        }
        let baseline = editor.baseline.clone();
        let name = name.to_owned();
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| {
                anyhow::anyhow!(lang.text("宿主尚未启动", "Host has not started"))
            })?;
            host.rename(&baseline, &name).map(|_| ())
        });
        self.save_setting(job, window, cx);
    }

    pub(super) fn save_setting(
        &mut self,
        job: Task<anyhow::Result<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = window.window_handle();
        self.settings.error = None;
        self.focus_page(window, cx);
        self.settings.saving = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let destination = weak.update(cx, |this, cx| {
                cx.notify();
                if let Err(e) = result {
                    this.settings.saving = None;
                    this.settings.error = Some(e.to_string());
                    return None;
                }
                let next = this.settings.destination.take().or_else(|| {
                    this.settings
                        .updates
                        .as_ref()
                        .filter(|u| u.from_discovery)
                        .map(|_| Target::Page(Page::Plugins))
                });
                if next.is_none()
                    && let Some(updates) = &mut this.settings.updates
                {
                    updates.editor = None;
                    this.settings.saving = None;
                } else {
                    this.settings = Settings::default();
                }
                next
            });
            if let Ok(Some(target)) = destination {
                let _ = handle.update(cx, |_, window, cx| {
                    weak.update(cx, |this, cx| this.follow_target(target, window, cx))
                });
            }
        }));
        cx.notify();
    }
}
