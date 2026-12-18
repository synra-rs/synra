use super::{Source, Workspace};
use crate::workspace::Page;
use gpui::{App, Context, Entity, Focusable, Subscription, Task, Window, prelude::*};
use std::sync::Arc;
use synra_host::{Discovery, UpdateSources};
use synra_ui::TextField;

pub(crate) struct Browser {
    pub open: bool,
    pub field: Entity<TextField>,
    _watch: Subscription,
    pub by_name: bool,
    pub uninstalled: bool,
    results: Option<Arc<Discovery>>,
    job: Option<Task<()>>,
    pub failed: bool,
}

impl Browser {
    pub fn reset_sources(&mut self) {
        self.job = None;
        self.results = None;
        self.failed = false;
    }

    pub fn pending(&self) -> bool {
        self.job.is_some()
    }

    pub fn current(&self, sources: &UpdateSources, cx: &App) -> Option<&Arc<Discovery>> {
        let query = self.field.read(cx).valid_text()?;
        self.results
            .as_ref()
            .filter(|page| page.matches(query, sources))
    }
}

impl Workspace {
    pub(crate) fn open_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugins.busy() || self.live.recovery.plugins_paused() {
            return;
        }
        self.plugins.clear_draft();
        self.plugins.error = None;
        let browser = self.plugins.discover.get_or_insert_with(|| {
            let field = cx.new(|cx| {
                TextField::entry("@scope/name", Discovery::LIMIT, cx).preserve_on_escape()
            });
            Browser {
                open: true,
                _watch: cx.observe(&field, |this, _, cx| {
                    if let Some(browser) = &mut this.plugins.discover {
                        browser.failed = false;
                    }
                    cx.notify();
                }),
                field,
                by_name: false,
                uninstalled: false,
                results: None,
                job: None,
                failed: false,
            }
        });
        browser.open = true;
        browser.field.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(crate) fn discovery_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Page::Settings, window, cx);
        self.open_updates(window, cx);
        self.edit_sources(window, cx);
        if let Some(updates) = &mut self.settings.updates {
            updates.origin = crate::workspace::updates::Origin::Discovery;
        }
    }

    pub(crate) fn search_plugins(
        &mut self,
        more: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        if self.plugins.busy()
            || self.live.recovery.plugins_paused()
            || snapshot.plugins.review.is_some()
        {
            return;
        }
        let Some(browser) = &self.plugins.discover else {
            return;
        };
        let Some(query) = browser.field.read(cx).valid_text() else {
            return;
        };
        if !browser.open || browser.pending() {
            return;
        }
        let sources = snapshot.plugins.sources.clone();
        if sources.text().is_none_or(str::is_empty) {
            self.discovery_sources(window, cx);
            return;
        }
        let previous = if more {
            let Some(page) = browser.current(&sources, cx).filter(|page| page.has_more()) else {
                return;
            };
            Some(page.clone())
        } else {
            None
        };
        let slot = slot.clone();
        let query = query.to_owned();
        let request = query.clone();
        let job = cx.background_executor().spawn(async move {
            slot.get()?
                .discover_plugins(&sources, &request, previous.as_deref())
                .ok()
        });
        let browser = self.plugins.discover.as_mut().unwrap();
        if !more {
            browser.results = None;
        }
        self.plugins.error = None;
        browser.failed = false;
        browser.job = Some(cx.spawn(async move |weak, cx| {
            let page = job.await;
            let _ = weak.update(cx, |this, cx| {
                let Some(browser) = &mut this.plugins.discover else {
                    return;
                };
                browser.job = None;
                if browser.field.read(cx).valid_text() == Some(&query) {
                    if let Some(page) = page {
                        browser.results = Some(Arc::new(page));
                    } else {
                        browser.failed = true;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn download_listing(
        &mut self,
        page: &Arc<Discovery>,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        let Some(browser) = &self.plugins.discover else {
            return;
        };
        if self.plugins.busy()
            || browser.pending()
            || !browser.open
            || !browser
                .current(&snapshot.plugins.sources, cx)
                .is_some_and(|p| Arc::ptr_eq(p, page))
        {
            return;
        }
        let Some(item) = page.items().get(index).cloned() else {
            return;
        };
        let message = crate::language::language(cx).text(
            "下载或校验失败，请核对来源、版本和签名后重新搜索。",
            "Download or verification failed. Check the source, version and signature, then search again.",
        );
        self.focus_page(window, cx);
        self.download_package(
            item.id().to_owned(),
            message,
            move |host, ticket| host.review_listing(&item, ticket),
            cx,
        );
    }
}
