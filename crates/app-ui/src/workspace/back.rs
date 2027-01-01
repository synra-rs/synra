//! Reduce one level at a time. Menus, IME, dialogs and search own their events
//! before workspace navigation. The window size never decides whether to exit.
use super::{AuditAction, Page, Workspace};
use gpui::{Context, KeyDownEvent, Window};

impl Workspace {
    pub(super) fn back(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.expanded_share.take().is_some() {
            cx.notify();
            return;
        }
        match self.page {
            Page::Settings => {
                #[cfg(windows)]
                if self.settings.system {
                    self.show_system(false, w, cx);
                    return;
                }
                if self.settings.editor.is_some() || self.settings.updates.is_some() {
                    self.back_from_edit(w, cx);
                    return;
                }
                if self.settings.publishers.is_some() {
                    self.back_from_publishers(w, cx);
                    return;
                }
                if self.settings.diagnostics.is_some() {
                    self.close_diagnostics(w, cx);
                    return;
                }
            }
            Page::Plugins => {
                if self.cancel_package_review(false, w, cx) {
                    return;
                }
                if let Some(download) = &self.plugins.download {
                    self.cancel_download(&download.ticket, w, cx);
                    return;
                }
                if let Some(panel) = &self.plugins.inspection {
                    self.audit_action(&panel.key.clone(), AuditAction::Back, w, cx);
                    return;
                }
                if self.plugins.choosing.is_some() {
                    self.focus_page(w, cx);
                    self.cancel_sync(cx);
                    return;
                }
                if self.plugins.busy() {
                    return;
                }
                if self.plugins.confirm.take().is_some() || self.plugins.draft.take().is_some() {
                    self.focus_page(w, cx);
                    cx.notify();
                    return;
                }
                if self.plugins.pending_open {
                    self.plugins.pending_open = false;
                    self.focus_page(w, cx);
                    cx.notify();
                    return;
                }
                if self.back_to_list(w, cx) || self.plugin_search_key(event, w, cx) {
                    return;
                }
            }
            Page::Devices => {
                if self.back_to_list(w, cx) {
                    return;
                }
            }
            Page::Preview => {
                self.navigate(Page::Devices, w, cx);
                return;
            }
            Page::Home => {
                if let Some(back) = cx.try_global::<crate::RootBack>() {
                    (back.0)();
                }
                return;
            }
        }
        self.navigate(Page::Home, w, cx);
    }
}
