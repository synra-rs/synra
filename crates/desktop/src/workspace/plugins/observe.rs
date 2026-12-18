//! Reads follow state changes or a one-shot guest deadline. Idle pages never poll.
use std::time::Duration;

use gpui::Context;
use synra_host::{PageChanges, PageUpdate};

use super::Workspace;

impl Workspace {
    pub(super) fn watch_surface(&mut self, changes: PageChanges, cx: &mut Context<Self>) {
        self.plugins.page_watch = Some(cx.spawn(async move |weak, cx| {
            while changes.changed().await {
                // Sample bursts at most ten times a second. Keep the next hint if it
                // arrives while a read is queued or executing.
                let delay = cx.background_executor().timer(Duration::from_millis(100));
                if changes.while_active(delay).await.is_none() || !changes.coalesce() {
                    break;
                }
                let read = weak.update(cx, |this, cx| this.observe_page(&changes, cx));
                let Ok(read) = read else { return };
                let Some(read) = read else { continue };
                let Some(result) = changes.while_active(read).await else {
                    break;
                };
                let _ = weak.update(cx, |this, cx| this.update_page(&changes, result, cx));
            }
            let _ = weak.update(cx, |this, cx| this.expire_page(&changes, cx));
        }));
    }

    fn observe_page(
        &mut self,
        changes: &PageChanges,
        cx: &mut Context<Self>,
    ) -> Option<impl Future<Output = PageUpdate> + use<>> {
        let panel = &mut self.plugins;
        let page = panel.surface.as_ref()?;
        if !changes.belongs_to(page) || page.suspended() {
            return None;
        }
        if panel.busy() || panel.file.is_some() || panel.sync.is_some() {
            panel.deferred_refresh = true;
            return None;
        }
        if panel.error.is_some() {
            return None;
        }
        match page.observe() {
            Ok(read) => Some(read),
            Err(error) => {
                panel.error = Some(error.to_string());
                cx.notify();
                None
            }
        }
    }

    fn update_page(&mut self, changes: &PageChanges, result: PageUpdate, cx: &mut Context<Self>) {
        let Some(page) = self
            .plugins
            .surface
            .as_mut()
            .filter(|p| changes.belongs_to(p))
        else {
            return;
        };
        match page.apply_change(result) {
            Ok(false) => return,
            Ok(true) => {}
            Err(error) => self.plugins.error = Some(error.to_string()),
        }
        self.plugins.editors.reconcile(Some(page), cx);
        cx.notify();
    }

    fn expire_page(&mut self, changes: &PageChanges, cx: &mut Context<Self>) {
        // Even a pending file confirmation must disappear on revocation.
        if self
            .plugins
            .surface
            .as_ref()
            .is_some_and(|page| changes.belongs_to(page) && page.session().is_none())
        {
            self.plugins.clear_draft();
            self.plugins.error = Some(
                crate::language::language(cx)
                    .text(
                        "插件页面已失效，请重新打开",
                        "Plugin page expired. Reopen it to continue.",
                    )
                    .into(),
            );
            cx.notify();
        }
    }
}
