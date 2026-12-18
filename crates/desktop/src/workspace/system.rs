//! The OS registration belongs to this user, not a device or a plugin.
//! Keep in-flight work on the workspace when the settings pane is closed.
use std::sync::Arc;

use super::{Page, Workspace};
use crate::resident::login::{Action, Registration, Report, Status};
use gpui::{Context, Task, Window};

#[derive(Default)]
pub(crate) struct System {
    registration: Arc<Registration>,
    pending: Option<Task<()>>,
    pub report: Option<Report>,
    pub shortcut_failed: bool,
    pub tray_failed: bool,
    pub receipts: super::receipts::Receipts,
}

impl Workspace {
    pub(crate) fn show_system(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Settings
            || self.settings.editor.is_some()
            || self.settings.diagnostics.is_some()
            || self.controls.is_none()
        {
            return;
        }
        self.settings.system = open;
        if open {
            self.login_action(Action::Refresh, cx);
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(crate) fn login_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(controls) = &mut self.controls else {
            return;
        };
        if !self.settings.system || self.system.pending.is_some() || controls.signals.stopping() {
            return;
        }
        let status = self.system.report.map(|r| r.status);
        match action {
            Action::Refresh => controls.check_tray(cx),
            Action::Register if status == Some(Status::Absent) => {}
            Action::Remove if status == Some(Status::Registered) => {}
            _ => return,
        }
        let entry = self.system.registration.clone();
        self.system.report = None;
        let worker = cx
            .background_executor()
            .spawn(async move { entry.run(action) });
        self.system.pending = Some(cx.spawn(async move |weak, cx| {
            let report = worker.await;
            let _ = weak.update(cx, |this, cx| {
                this.system.pending = None;
                this.system.report = Some(report);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn retry_shortcut(&mut self, cx: &mut Context<Self>) {
        if let Some(controls) = &mut self.controls {
            controls.retry_shortcut();
            self.system.shortcut_failed = !controls.shortcut;
            cx.notify();
        }
    }

    pub(crate) fn retry_tray(&mut self, cx: &mut Context<Self>) {
        if let Some(controls) = &mut self.controls {
            controls.retry_tray(cx);
            self.system.tray_failed = !controls.tray;
            cx.notify();
        }
    }
}
