use super::{Context, PluginKey, Source, Task, Window, Workspace};
use crate::workspace::Page;
use synra_host::PluginActivity;

pub(crate) struct Inspection {
    pub key: PluginKey,
    bookmarks: Vec<synra_host::ActivityBookmark>,
    pub report: Option<PluginActivity>,
    pub confirm: bool,
    pub pending: Option<Task<()>>,
}

#[derive(Clone, Copy)]
pub(crate) enum AuditAction {
    Open,
    Read(u32),
    Ask,
    Clear,
    Back,
}

impl Workspace {
    pub(crate) fn audit_action(
        &mut self,
        key: &PluginKey,
        action: AuditAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use AuditAction::*;
        if self.page != Page::Plugins
            || self.plugins.busy()
            || self.palette.is_some()
            || self.plugins.discovering()
            || self.plugins.surface.is_some()
            || self.plugins.draft.is_some()
            || self.plugins.confirm.is_some()
            || self.plugins.choosing.is_some()
        {
            return;
        }
        let Some(library) = self.live.snapshot.as_ref().map(|s| &s.plugins) else {
            return;
        };
        if library.review.is_some()
            || self
                .installed
                .index
                .current(library)
                .is_none_or(|c| c.key != *key)
        {
            return;
        }
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let slot = slot.clone();
        if matches!(action, Open) && self.plugins.inspection.is_none() {
            self.plugins.error = None;
            self.plugins.notice = None;
            self.plugins.inspection = Some(Inspection {
                key: key.clone(),
                bookmarks: Vec::new(),
                report: None,
                confirm: false,
                pending: None,
            });
        }
        self.focus_page(window, cx);
        let Some(panel) = self.plugins.inspection.as_mut().filter(|p| &p.key == key) else {
            return;
        };
        cx.notify();
        let page = match action {
            Back => {
                if panel.confirm {
                    panel.confirm = false;
                } else {
                    self.plugins.inspection = None;
                }
                return;
            }
            _ if panel.pending.is_some() => return,
            Ask if panel.report.as_ref().is_some_and(|a| !a.rows.is_empty()) => {
                panel.confirm = true;
                return;
            }
            Clear if panel.confirm => None,
            Open if panel.report.is_none() => Some(0),
            Read(page) if !panel.confirm => Some(page),
            _ => return,
        };
        panel.confirm = false;

        let bookmark = match page {
            Some(n) if n > 0 => {
                let Some(mark) = panel.bookmarks.get(n as usize - 1) else {
                    return;
                };
                Some(mark.clone())
            }
            _ => None,
        };
        let key = key.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot.get()?;
            match (page, bookmark) {
                (_, Some(mark)) => host.plugin_activity_after(mark),
                (Some(n), None) => host.plugin_activity(key, n),
                (None, None) => host.clear_plugin_activity(key),
            }
            .ok()
        });
        // The continuation belongs to this panel. Dropping it on navigation
        // prevents a delayed reply from replacing another plugin's report.
        panel.pending = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                if let Some(panel) = &mut this.plugins.inspection {
                    panel.pending = None;
                    if let Some(report) = &result {
                        panel.bookmarks.truncate(report.page as usize);
                        panel.bookmarks.extend(report.next.clone());
                    }
                    panel.report = result;
                    cx.notify();
                }
            });
        }));
    }
}
