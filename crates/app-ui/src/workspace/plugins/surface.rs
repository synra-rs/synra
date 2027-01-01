use gpui::{AppContext, Context};
use synra_host::{Activation, PageUpdate, PluginKey};

use super::{Source, Workspace};

impl Workspace {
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

    pub(crate) fn resume_surface(&mut self, cx: &mut Context<Self>) {
        // A confirmed transfer can still be unwinding after suspension.
        // Restore the publication even while that command keeps controls disabled.
        if let Some(page) = self.plugins.surface.as_mut().filter(|p| p.suspended()) {
            let request = page.refresh();
            self.await_surface(request, cx);
        }
    }

    fn can_open_surface(&self, key: &PluginKey) -> bool {
        self.active_detail(key).is_some_and(|card| card.has_view)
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
        if self.plugins.busy() || !self.can_open_surface(&key) {
            return;
        }
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        let Some(ticket) = crate::guest::Reservation::acquire(snapshot.epoch, &key, cx) else {
            return;
        };
        let slot = slot.clone();
        self.focus_page(window, cx);
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugins.page_request = Some(cx.spawn_in(window, async move |weak, cx| {
            let result = match slot.get() {
                Some(host) => host.open_plugin_page(key.clone()).await,
                None => Err(anyhow::anyhow!(
                    lang.text("宿主尚未启动", "Host has not started")
                )),
            };
            let opening = weak.update_in(cx, |this, window, cx| {
                if !this.can_open_surface(&key) {
                    this.plugins.page_request = None;
                    cx.notify();
                    return None;
                }
                match result {
                    Ok(page) if page.session().is_some() => {
                        if let Some(service) = cx.try_global::<crate::ClipboardService>() {
                            (service.0)(&page);
                        } else {
                            #[cfg(windows)]
                            page.attach_system_clipboard();
                        }
                        #[cfg(feature = "smoke")]
                        ticket.timeline.verified();
                        if cx.try_global::<crate::SingleWindow>().is_some() {
                            this.plugins.page_request = None;
                            this.embed_guest(ticket, page, window, cx);
                            return None;
                        }
                        let source = this.source.clone();
                        let options = crate::guest::options(&key, cx);
                        Some(cx.open_window(options, move |w, cx| {
                            cx.new(|cx| Self::new_guest(source, ticket, page, w, cx))
                        }))
                    }
                    failed => {
                        this.plugins.page_request = None;
                        this.plugins.error = Some(match failed {
                            Err(error) => error.to_string(),
                            Ok(_) => lang
                                .text(
                                    "插件页面已失效，请重新打开",
                                    "Plugin page expired. Reopen it to continue.",
                                )
                                .into(),
                        });
                        cx.notify();
                        None
                    }
                }
            });
            if let Ok(Some(opening)) = opening {
                let result = opening.await;
                let _ = weak.update(cx, |this, cx| {
                    this.plugins.page_request = None;
                    if result.is_err() {
                        this.plugins.error = Some(
                            lang.text(
                                "插件窗口打开失败，请重试。",
                                "Could not open the plugin window. Try again.",
                            )
                            .into(),
                        );
                    }
                    cx.notify();
                });
            }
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
            if page
                .session()
                .and_then(|s| s.gesture_activation(event.node()))
                .is_some()
            {
                if let Some(service) = cx.try_global::<crate::TouchService>() {
                    match page.gesture_offer(event.node()) {
                        Ok(offer) => (service.0)(offer),
                        Err(error) => self.plugins.error = Some(error.to_string()),
                    }
                    cx.notify();
                }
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
                    #[cfg(feature = "smoke")]
                    let start = std::time::Instant::now();
                    let request = page.activate(event);
                    #[cfg(feature = "smoke")]
                    let request = request.map(|pending| {
                        let times = self.guest.as_ref().map(|g| g.timeline().clone());
                        async move {
                            let update = pending.await;
                            if let Some(times) = times {
                                times.button_reply(start);
                            }
                            update
                        }
                    });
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
        if self.plugins.busy() || self.guest.as_ref().is_some_and(|guest| !guest.active) {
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
                                    if let Some(action) = page.take_file_action() {
                                        match action.reveal() {
                                            Ok(path) => cx.reveal_path(&path),
                                            Err(error) => {
                                                this.plugins.error = Some(error.to_string())
                                            }
                                        }
                                    }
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
