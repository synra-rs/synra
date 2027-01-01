//! Both a separate plugin window and an embedded page hand off to their
//! owning workspace. Only the host can resolve a private file and review it.
use super::*;
use synra_host::{FileAction, RequestId};

impl Workspace {
    pub(crate) fn review_document(&mut self, action: FileAction, cx: &mut Context<Self>) {
        let Some(guest) = self.guest.as_ref().filter(|g| g.active && !g.picking) else {
            return;
        };
        let owner = guest.ticket.owner.get();
        let epoch = guest.ticket.epoch;
        let origin = cx.weak_entity();

        // An embedded guest and its owner share the same GPUI window.
        // Finish the current update before borrowing that window again.
        gpui::App::defer(cx, move |cx| {
            let opened = owner.is_some_and(|owner| {
                owner
                    .update(cx, |parent, window, cx| {
                        parent.accept_document(epoch, origin.entity_id(), action, window, cx)
                    })
                    .unwrap_or(false)
            });
            if !opened {
                let _ = origin.update(cx, |view, cx| {
                    view.plugins.error = Some(crate::language::language(cx).text(
                        "无法打开安装包，请检查文件或先完成当前操作",
                        "Cannot open the package. Check the file or finish the current action.",
                    ).into());
                    cx.notify();
                });
            }
        });
    }

    fn accept_document(
        &mut self,
        epoch: RequestId,
        origin: gpui::EntityId,
        action: FileAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.ready_for_package()
            || self.live.snapshot.as_ref().is_none_or(|s| s.epoch != epoch)
            || self
                .embedded
                .as_ref()
                .is_some_and(|view| view.entity_id() != origin)
        {
            return false;
        }
        // Resolve before detaching the guest. Closing the page invalidates its file grant.
        let Ok(path) = action.open_path() else {
            return false;
        };
        self.navigate(Page::Plugins, window, cx);
        if self.page != Page::Plugins {
            return false;
        }
        self.embedded = None;
        self.plugins.show_installed();
        self.focus_page(window, cx);
        self.review_plugin(path, cx);
        #[cfg(windows)]
        if let Some(controls) = &self.controls {
            controls.signals.show();
        } else {
            window.activate_window();
        }
        cx.notify();
        true
    }
}
