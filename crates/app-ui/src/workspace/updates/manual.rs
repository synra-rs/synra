//! Manual registry checks are owned by the updates page. Leaving the page
//! withdraws a pending result even when it is already queued on the host.
use super::*;
use gpui::Task;
use synra_host::DownloadTicket;

pub(crate) struct Checking {
    pub key: PluginKey,
    pub ticket: DownloadTicket,
    _task: Task<()>,
}

impl Drop for Checking {
    fn drop(&mut self) {
        let _ = self.ticket.cancel();
    }
}

impl Workspace {
    pub(crate) fn installed_updates(
        &mut self,
        key: &PluginKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Plugins
            || self.plugins.busy()
            || self.plugins.discovering()
            || self.plugins.inspection.is_some()
            || self.plugins.choosing.is_some()
            || self.plugins.confirm.is_some()
            || self.plugins.draft.is_some()
            || self.live.recovery.plugins_paused()
        {
            return;
        }
        let Some(snapshot) = self.live.snapshot.as_ref() else {
            return;
        };
        let library = &snapshot.plugins;
        if !library.ready
            || library.review.is_some()
            || self
                .installed
                .index
                .current(library)
                .is_none_or(|p| &p.key != key)
        {
            return;
        }
        self.navigate(Page::Settings, window, cx);
        self.open_updates(window, cx);
        if let Some(updates) = &mut self.settings.updates {
            updates.origin = Origin::Installed(key.clone());
        }
    }

    pub(crate) fn cancel_check(
        &mut self,
        ticket: &DownloadTicket,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ticket.cancel() {
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn check_update(
        &mut self,
        key: PluginKey,
        baseline: UpdateSources,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(updates) = &mut self.settings.updates else {
            return;
        };
        if updates.editor.is_some()
            || updates.checking.is_some()
            || updates.target().is_some_and(|target| target != &key)
            || self.live.recovery.plugins_paused()
            || self.plugins.busy()
        {
            return;
        }
        self.settings.error = None;
        self.plugins.error = None;
        updates.cancelled = false;
        let slot = slot.clone();
        let selected = key.clone();
        let ticket = DownloadTicket::default();
        let request = ticket.clone();
        let job = cx.background_executor().spawn(async move {
            slot.get().is_some_and(|host| {
                host.check_plugin_update(selected, &baseline, request)
                    .is_ok()
            })
        });
        let task = cx.spawn(async move |weak, cx| {
            let ok = job.await;
            let _ = weak.update(cx, |this, cx| {
                let lang = crate::language::language(cx);
                if let Some(updates) = &mut this.settings.updates
                    && let Some(done) = updates.checking.take()
                {
                    updates.cancelled = done.ticket.cancelled();
                    if !ok && !updates.cancelled {
                        let message = lang.text(
                            "检查失败，请核对插件和来源。上次结果保持不变。",
                            "Check failed. Review the plugin and sources. Previous results are unchanged.",
                        );
                        this.settings.error = Some(message.into());
                    }
                    cx.notify();
                }
            });
        });
        updates.checking = Some(Checking {
            key,
            ticket,
            _task: task,
        });
        cx.notify();
    }
}
