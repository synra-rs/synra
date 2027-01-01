//! Reads follow state changes or a one-shot guest deadline. Idle pages never poll.
use std::time::Duration;

use gpui::Context;
use synra_host::{PageChanges, PageUpdate};

use super::Workspace;

impl Workspace {
    pub(crate) fn watch_surface(&mut self, changes: PageChanges, cx: &mut Context<Self>) {
        self.plugins.page_watch = Some(cx.spawn(async move |weak, cx| {
            let timer = cx.background_executor().clone();
            let mut reader = cx.clone();
            crate::renderer::observe(
                &changes,
                || timer.timer(Duration::from_millis(100)),
                || {
                    weak.update(&mut reader, |this, cx| this.observe_page(&changes, cx))
                        .ok()
                        .flatten()
                },
                |result| {
                    let _ = weak.update(cx, |this, cx| this.update_page(&changes, result, cx));
                },
            )
            .await;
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
            self.retire_guest(cx);
        }
    }
}
