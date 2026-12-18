//! Reads follow state changes or a one-shot guest deadline. Idle pages never poll.
use std::time::Duration;

use gpui::Context;
use synra_host::PageChanges;

use super::Workspace;

impl Workspace {
    pub(super) fn watch_surface(&mut self, changes: PageChanges, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        self.plugins.page_watch = Some(cx.spawn(async move |weak, cx| {
            while changes.changed().await {
                // Sample bursts at most ten times a second. Keep the next hint if it
                // arrives while a read is queued or executing.
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if !changes.coalesce() {
                    break;
                }
                let read = weak.update(cx, |this, cx| {
                    let panel = &mut this.plugins;
                    let page = panel.surface.as_ref()?;
                    if page.suspended() {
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
                });
                let Ok(read) = read else { return };
                let Some(read) = read else { continue };
                let result = read.await;
                let _ = weak.update(cx, |this, cx| {
                    let Some(page) = &mut this.plugins.surface else {
                        return;
                    };
                    match page.apply_change(result) {
                        Ok(false) => return,
                        Ok(true) => {}
                        Err(error) => this.plugins.error = Some(error.to_string()),
                    }
                    this.plugins.editors.reconcile(Some(page), cx);
                    cx.notify();
                });
            }
            // Closure is independent of the one-slot queue. Even a pending file
            // confirmation must disappear if the instance is discarded.
            let _ = weak.update(cx, |this, cx| {
                if this
                    .plugins
                    .surface
                    .as_ref()
                    .is_some_and(|page| page.session().is_none())
                {
                    this.plugins.clear_draft();
                    this.plugins.error = Some(
                        lang.text(
                            "插件页面已失效，请重新打开",
                            "Plugin page expired. Reopen it to continue.",
                        )
                        .into(),
                    );
                    cx.notify();
                }
            });
        }));
    }
}
