use gpui::Context;
use synra_host::{Activation, PageUpdate, PluginKey};

use super::{Source, Workspace};

impl Workspace {
    #[cfg(any(windows, feature = "smoke"))]
    pub(crate) fn suspend_surface(&mut self, cx: &mut Context<Self>) {
        self.plugins.editors.clear();
        self.plugins.clear_sync();
        self.plugins.page_request = None;
        self.plugins.file = None;
        self.plugins.deferred_refresh = false;
        if let Some(page) = &mut self.plugins.surface {
            page.suspend();
            cx.notify();
        }
    }

    #[cfg(any(windows, feature = "smoke"))]
    pub(crate) fn resume_surface(&mut self, cx: &mut Context<Self>) {
        // A confirmed transfer can still be unwinding after suspension.
        // Restore the publication even while that command keeps controls disabled.
        if let Some(page) = self.plugins.surface.as_mut().filter(|p| p.suspended()) {
            let request = page.refresh();
            self.await_surface(request, cx);
        }
    }

    // A rendered click may arrive after navigation or after the first open
    // completed. Never close the current session to service a stale click.
    fn can_open_surface(&self, key: &PluginKey) -> bool {
        self.page == crate::workspace::Page::Plugins
            && self.palette.is_none()
            && !self.live.recovery.plugins_paused()
            && !self.plugins.busy()
            && !self.plugins.discovering()
            && self.plugins.surface.is_none()
            && self.plugins.confirm.is_none()
            && self.plugins.draft.is_none()
            && self.plugins.inspection.is_none()
            && self.plugins.choosing.is_none()
            && self.plugins.sync.is_none()
            && self.live.snapshot.as_ref().is_some_and(|snapshot| {
                let library = &snapshot.plugins;
                library.ready
                    && library.review.is_none()
                    && self
                        .installed
                        .index
                        .current(library)
                        .is_some_and(|card| card.key == *key && card.active && card.has_view)
            })
    }

    pub(crate) fn open_surface(
        &mut self,
        key: PluginKey,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let lang = crate::language::language(cx);
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if !self.can_open_surface(&key) {
            return;
        }
        let slot = slot.clone();
        self.focus_page(window, cx);
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugins.page_request = Some(cx.spawn(async move |weak, cx| {
            let result = match slot.get() {
                Some(host) => host.open_plugin_page(key).await,
                None => Err(anyhow::anyhow!(
                    lang.text("宿主尚未启动", "Host has not started")
                )),
            };
            let _ = weak.update(cx, |this, cx| {
                this.plugins.page_request = None;
                match result {
                    Ok(mut page)
                        if this.can_open_surface(page.key()) && page.session().is_some() =>
                    {
                        if let Some(changes) = page.take_changes() {
                            this.watch_surface(changes, cx);
                        }
                        this.plugins.editors.reconcile(Some(&page), cx);
                        this.plugins.surface = Some(page);
                    }
                    Ok(_) => (), // Drop the lease if the selected plugin changed while opening.
                    Err(error) => this.plugins.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn activate_surface(&mut self, event: &Activation, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        if self.plugins.busy() {
            return;
        }
        if let Some(page) = &mut self.plugins.surface {
            // A stale button must not clear a draft or read text from a newer binding.
            if !page.session().is_some_and(|session| session.accepts(event)) {
                return;
            }
            if let Some(editor) = self.plugins.editors.get(event.node()) {
                let Some(text) = editor.read(cx).draft() else {
                    self.plugins.notice = Some(
                        lang.text("请先完成单行文本输入", "Finish the text entry first.")
                            .into(),
                    );
                    cx.notify();
                    return;
                };
                let request = page.submit_text(event, text.to_owned());
                if request.is_ok() {
                    self.plugins.editors.clear();
                }
                self.plugins.notice = None;
                self.await_surface(request, cx);
                return;
            }
            self.plugins.notice = None;
            self.plugins.editors.clear();
            match page.begin_file(event) {
                Ok(Some(request)) => self.choose_attachment(request, cx),
                Ok(None) => {
                    let request = page.activate(event);
                    self.await_surface(request, cx);
                }
                Err(error) => {
                    self.plugins.error = Some(error.to_string());
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn refresh_surface(&mut self, cx: &mut Context<Self>) {
        if self.plugins.busy() {
            return;
        }
        if let Some(page) = &mut self.plugins.surface {
            let request = page.refresh();
            self.await_surface(request, cx);
        }
    }

    pub(super) fn await_surface(
        &mut self,
        request: anyhow::Result<impl Future<Output = PageUpdate> + 'static>,
        cx: &mut Context<Self>,
    ) {
        self.plugins.error = None;
        match request {
            Ok(request) => {
                self.plugins.page_request = Some(cx.spawn(async move |weak, cx| {
                    let update = request.await;
                    let _ = weak.update(cx, |this, cx| {
                        this.plugins.page_request = None;
                        if let Some(page) = &mut this.plugins.surface {
                            match page.apply(update) {
                                Err(error) => this.plugins.error = Some(error.to_string()),
                                Ok(Some(plan)) => this.review_sync(plan, cx),
                                Ok(None) => {
                                    if std::mem::take(&mut this.plugins.deferred_refresh) {
                                        page.request_refresh();
                                    }
                                }
                            }
                        }
                        this.plugins
                            .editors
                            .reconcile(this.plugins.surface.as_ref(), cx);
                        cx.notify();
                    });
                }));
            }
            Err(error) => self.plugins.error = Some(error.to_string()),
        }
        cx.notify();
    }
}
