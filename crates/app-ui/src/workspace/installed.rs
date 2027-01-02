use super::Workspace;
use crate::model::installed::{Filter, Installed};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, ScrollStrategy, Subscription,
    UniformListScrollHandle, Window, prelude::*,
};
use synra_host::{Language, PluginKey, PluginLibrary};
use synra_ui::TextField;

pub(crate) struct Search {
    pub index: Installed,
    pub field: Entity<TextField>,
    pub list: FocusHandle,
    pub scroll: UniformListScrollHandle,
    _watch: Subscription,
}

fn label(lang: Language) -> &'static str {
    lang.text("搜索已安装插件", "Search installed plugins")
}

impl Search {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        let lang = crate::language::language(cx);
        let field = cx.new(|cx| TextField::entry(label(lang), 256, cx));
        let watch = cx.observe(&field, |this, field, cx| {
            if let Some(text) = field.read(cx).valid_text() {
                let filter = this.installed.index.filter;
                if this.installed.index.set(text, filter) {
                    this.plugins.clear_draft();
                    this.installed.scroll_to_selection();
                }
            }
            cx.notify();
        });
        Self {
            field,
            _watch: watch,
            index: Installed::default(),
            list: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn relabel(&self, lang: Language, cx: &mut App) {
        self.field
            .update(cx, |field, cx| field.set_label(label(lang), cx));
    }

    pub fn composing(&self, window: &Window, cx: &App) -> bool {
        self.field.focus_handle(cx).is_focused(window) && self.field.read(cx).composing()
    }

    pub(crate) fn scroll_to_selection(&self) {
        if let Some(index) = self.index.position() {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        } else {
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }

    pub fn reveal(&mut self, id: String, cx: &mut App) {
        // A global search result, confirmed install or upgrade explicitly names its target.
        self.field.update(cx, |field, cx| field.reset_entry("", cx));
        self.index.reveal(id);
        self.scroll_to_selection();
    }
}

impl Workspace {
    pub(crate) fn follow_installed(&mut self, library: &PluginLibrary) {
        let previous = self.installed.index.position();
        self.installed.index.refresh(library);
        let current = self.installed.index.position();
        use synra_host::PluginAction::{Disable, Enable, Reload, Remove, Revoke};
        let selected = self.installed.index.current(library);
        let stale =
            |key: &PluginKey| library.review.is_some() || selected.is_none_or(|p| p.key != *key);
        if matches!(&self.plugins.confirm, Some(Enable(key) | Disable(key) | Reload(key) | Remove(key) | Revoke(key)) if stale(key))
        {
            self.plugins.confirm = None;
        }
        if self
            .plugins
            .draft
            .as_ref()
            .is_some_and(|(key, _)| stale(key))
        {
            self.plugins.draft = None;
        }
        if self
            .plugins
            .inspection
            .as_ref()
            .is_some_and(|panel| stale(&panel.key))
        {
            self.plugins.inspection = None;
        }
        if current != previous {
            self.installed.scroll_to_selection();
        }
        if previous.is_some() && current.is_none() && self.settings.publishers.is_none() {
            self.plugins.clear_draft();
        }
    }

    pub(crate) fn filter_installed(
        &mut self,
        filter: Filter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.installed.field.read(cx).valid_text() else {
            return;
        };
        if self.installed.index.set(text, filter) {
            self.plugins.clear_draft();
            self.installed.scroll_to_selection();
        }
        self.installed.field.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(crate) fn reset_installed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.installed
            .field
            .update(cx, |field, cx| field.reset_entry("", cx));
        self.filter_installed(Filter::All, window, cx);
    }

    pub(crate) fn select_installed(
        &mut self,
        key: &PluginKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        if self.plugins.busy()
            || snapshot.plugins.review.is_some()
            || !snapshot
                .plugins
                .installed
                .iter()
                .any(|card| card.key == *key)
            || !self.installed.index.select(key.id.as_str())
        {
            return;
        }
        self.plugins.show_installed();
        self.plugins.clear_draft();
        self.plugins.error = None;
        self.plugin_detail_key = Some(key.clone());
        if self.layout.compact {
            self.plugin_focus.focus(window, cx);
        } else {
            self.installed.list.focus(window, cx);
            self.installed.scroll_to_selection();
        }
        cx.notify();
    }

    pub(crate) fn toggle_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugins.discovering() {
            self.plugins.show_installed();
            self.plugins.error = None;
            self.installed.field.focus_handle(cx).focus(window, cx);
            self.installed.scroll_to_selection();
            cx.notify();
        } else {
            self.open_discovery(window, cx);
        }
    }

    pub(super) fn return_to_plugins(&mut self, window: &mut Window, cx: &mut App) -> bool {
        if self.plugins.busy()
            || self.plugins.discovering()
            || self
                .live
                .snapshot
                .as_ref()
                .is_none_or(|s| !s.plugins.ready || s.plugins.review.is_some())
        {
            return false;
        }
        self.plugin_detail_key = None;
        self.installed.field.focus_handle(cx).focus(window, cx);
        true
    }

    pub(super) fn plugin_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &event.keystroke;
        let find = key.key == "f" && key.modifiers.secondary(cx);
        if self.plugins.busy()
            || self
                .live
                .snapshot
                .as_ref()
                .is_none_or(|s| !s.plugins.ready || s.plugins.review.is_some())
        {
            return find;
        }
        if let Some(browser) = &self.plugins.discover
            && browser.open
            && (find || key.key == "escape" || !self.installed.list.is_focused(window))
        {
            if find {
                browser.field.focus_handle(cx).focus(window, cx);
            } else if key.key == "escape" && !event.is_held {
                self.toggle_discovery(window, cx);
                return true;
            }
            return find;
        }
        if find {
            return self.return_to_plugins(window, cx);
        }
        let field = self.installed.field.focus_handle(cx);
        let typing = field.is_focused(window);
        if !typing && !self.installed.list.is_focused(window) {
            return false;
        }
        let Some(query) = self.installed.field.read(cx).valid_text() else {
            return false;
        };
        match key.key.as_str() {
            "down" | "up" if self.installed.index.len() > 0 => {
                self.plugins.clear_draft();
                self.plugins.error = None;
                self.plugins.show_installed();
                self.installed.index.step(key.key == "down");
                self.installed.scroll_to_selection();
                cx.notify();
            }
            "enter" if !event.is_held => {
                if let Some(key) = self
                    .live
                    .snapshot
                    .as_ref()
                    .and_then(|s| self.installed.index.current(&s.plugins))
                    .map(|p| p.key.clone())
                {
                    self.select_installed(&key, window, cx);
                }
            }
            "escape" if !typing => return self.return_to_plugins(window, cx),
            "escape" => {
                if !query.is_empty() {
                    self.installed
                        .field
                        .update(cx, |field, cx| field.reset_entry("", cx));
                } else if self.installed.index.filtered() {
                    self.reset_installed(window, cx);
                } else {
                    self.focus_page(window, cx);
                }
            }
            _ => return false,
        }
        true
    }
}
