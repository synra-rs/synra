use gpui::Context;
use synra_host::{Activation, PageUpdate, PluginKey};

use super::{Source, Workspace};

impl Workspace {
    #[cfg(any(windows, feature = "smoke"))]
    pub(crate) fn suspend_surface(&mut self, cx: &mut Context<Self>) {
        self.plugins.clear_sync();
        self.plugins.page_request = None;
        self.plugins.file_expiry = None;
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

    pub(crate) fn open_surface(&mut self, key: PluginKey, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.plugins.busy() {
            return;
        }
        let slot = slot.clone();
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugins.page_request = Some(cx.spawn(async move |weak, cx| {
            let result = match slot.get() {
                Some(host) => host.open_plugin_page(key).await,
                None => Err(anyhow::anyhow!("宿主尚未启动")),
            };
            let _ = weak.update(cx, |this, cx| {
                this.plugins.page_request = None;
                match result {
                    Ok(mut page) => {
                        if let Some(changes) = page.take_changes() {
                            this.watch_surface(changes, cx);
                        }
                        this.plugins.surface = Some(page);
                    }
                    Err(error) => this.plugins.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn activate_surface(&mut self, event: &Activation, cx: &mut Context<Self>) {
        if self.plugins.busy() {
            return;
        }
        if let Some(page) = &mut self.plugins.surface {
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
                        cx.notify();
                    });
                }));
            }
            Err(error) => self.plugins.error = Some(error.to_string()),
        }
        cx.notify();
    }
}
