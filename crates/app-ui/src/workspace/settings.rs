//! A single profile draft owns focus and any pending navigation.
#[cfg(windows)]
mod applications;
mod profile;
use super::{Page, Source, Workspace};
use crate::diagnostics::{Diagnostics, metadata::EventDialog};
use crate::model::search::Target;
use gpui::{App, Context, Entity, Focusable, Subscription, Task, Window, prelude::*};
pub(crate) use profile::Field;
use synra_host::Snapshot;
use synra_ui::TextField;

pub(crate) struct EventLayer {
    pub view: Entity<EventDialog>,
    _dismiss: Subscription,
}

#[derive(Default)]
pub(crate) struct Settings {
    pub advanced: bool,
    pub scroll: gpui::ScrollHandle,
    #[cfg(windows)]
    pub system: bool,
    #[cfg(windows)]
    pub applications: applications::Applications,
    pub updates: Option<super::updates::Updates>,
    pub publishers: Option<usize>,
    pub diagnostics: Option<Entity<Diagnostics>>,
    pub event: Option<EventLayer>,
    inspection: Option<Subscription>,
    diagnostics_feedback: Option<Subscription>,
    pub editor: Option<profile::ProfileEditor>,
    pub destination: Option<Target>,
    pub error: Option<String>,
    pub saving: Option<Task<()>>,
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
        self.show_journal(host.diagnostics(), window, cx);
    }

    pub(super) fn show_journal(
        &mut self,
        journal: synra_host::diagnostics::Journal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entering = self.settings.diagnostics.is_none();
        let log = self.settings.diagnostics.get_or_insert_with(|| {
            let log = cx.new(|cx| Diagnostics::new(journal, cx));
            self.settings.inspection = Some(cx.subscribe_in(&log, window, Self::inspect_event));
            self.settings.diagnostics_feedback = Some(cx.observe(&log, |_, _, cx| cx.notify()));
            log
        });
        if entering && synra_ui::metrics::touch(window, cx) {
            self.settings_focus.focus(window, cx);
        } else {
            log.read(cx).search.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn inspect_event(
        &mut self,
        log: &Entity<Diagnostics>,
        entry: &synra_host::diagnostics::Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.diagnostics.as_ref() == Some(log)
            && self.live.incoming.is_none()
            && self.palette.is_none()
            && self.settings.event.is_none()
        {
            let view = cx.new(|cx| EventDialog::new(*entry, window, cx));
            let dismiss = cx.subscribe_in(&view, window, Self::dismiss_event);
            self.settings.event = Some(EventLayer {
                view,
                _dismiss: dismiss,
            });
            cx.notify();
        }
    }

    fn dismiss_event(
        &mut self,
        dialog: &Entity<EventDialog>,
        _: &gpui::DismissEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .settings
            .event
            .as_ref()
            .is_none_or(|layer| layer.view != *dialog)
        {
            return;
        }
        let owns_focus =
            dialog.read(cx).close.is_focused(window) || dialog.read(cx).copy.is_focused(window);
        self.settings.event = None;
        if owns_focus
            && self.live.incoming.is_none()
            && let Some(log) = &self.settings.diagnostics
        {
            log.read(cx).search.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    #[cfg(windows)]
    pub(crate) fn show_diagnostics(&self, visible: bool, cx: &mut Context<Self>) {
        if let Some(log) = &self.settings.diagnostics {
            log.update(cx, |panel, cx| panel.set_visible(visible, cx));
        }
    }

    pub(crate) fn close_diagnostics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.inspection = None;
        self.settings.event = None;
        self.settings.diagnostics_feedback = None;
        self.settings.diagnostics = None;
        if self.live.incoming.is_none() {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn save_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.source_edit().is_some() {
            self.save_sources(window, cx);
        } else {
            self.save_profile(window, cx);
        }
    }

    pub(crate) fn discard_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.source_edit().is_some() {
            self.discard_sources(window, cx);
        } else {
            self.discard_setting(window, cx);
        }
    }

    pub(crate) fn back_from_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.saving.is_some() {
            return;
        }
        if self.settings.destination.is_some() {
            self.continue_edit(window, cx);
        } else if self
            .settings
            .updates
            .as_ref()
            .is_some_and(|u| u.returns_to_plugins())
        {
            self.navigate(Page::Plugins, window, cx);
        } else if self.leave_settings(Target::Page(Page::Settings), cx) {
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    pub(super) fn leave_settings(&mut self, target: Target, cx: &mut Context<Self>) -> bool {
        // A second shortcut must not silently replace a pending destination.
        if self.settings.saving.is_some() || self.settings.destination.is_some() {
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
                        .filter(|u| u.returns_to_discovery())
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
