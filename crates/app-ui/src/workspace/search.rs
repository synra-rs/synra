mod route;

use super::{Source, Workspace};
use crate::model::search::{Results, SettingsAccess};
use gpui::{
    App, Context, Entity, Focusable, KeyDownEvent, ScrollStrategy, Subscription,
    UniformListScrollHandle, WeakFocusHandle, Window, prelude::*,
};
use synra_host::RequestId;
use synra_host::{Pairing, PointerPhase};
use synra_ui::TextField;

pub(crate) struct Palette {
    pub field: Entity<TextField>,
    _watch: Subscription,
    pub scroll: UniformListScrollHandle,
    previous: Option<WeakFocusHandle>,
    pub results: Results,
    pub generation: RequestId,
    pub painted: bool,
    query: Option<String>,
}

impl Palette {
    fn scroll_to_selection(&self) {
        if let Some(index) = self.results.active {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        } else {
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
}

impl Workspace {
    pub(super) fn typing(&self, window: &Window, cx: &App) -> bool {
        let focused = |field: &Entity<TextField>| field.focus_handle(cx).is_focused(window);
        focused(&self.field)
            || focused(&self.installed.field)
            || self
                .plugins
                .discover
                .as_ref()
                .is_some_and(|b| focused(&b.field))
            || self.plugins.editors.focused(window, cx)
            || self
                .settings
                .editor
                .as_ref()
                .is_some_and(|e| focused(&e.field))
            || self
                .settings
                .source_edit()
                .is_some_and(|e| focused(&e.field))
            || self
                .settings
                .diagnostics
                .as_ref()
                .is_some_and(|log| focused(&log.read(cx).search))
    }

    pub(crate) fn can_search(&self) -> bool {
        matches!(self.source, Source::Live(..))
            && self.settings.event.is_none()
            && self.settings.destination.is_none()
            && self.settings.saving.is_none()
            && self.live.confirm.is_none()
            && self.plugins.draft.is_none()
            && self.plugins.confirm.is_none()
            && !self.plugins.inspection.as_ref().is_some_and(|p| p.confirm)
            && self.plugins.choosing.is_none()
            && self.plugins.sync.is_none()
            && self.plugins.file.is_none()
            && self.live.snapshot.as_ref().is_some_and(|s| {
                s.plugins.review.is_none()
                    && !matches!(s.pairing, Some(Pairing::Incoming(_)))
                    && !s
                        .pointer
                        .as_ref()
                        .is_some_and(|p| p.phase != PointerPhase::Ended)
            })
    }

    pub(crate) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_search() || self.plugins.busy() || self.palette.is_some() {
            return;
        }
        let previous = window.focused(cx).map(|f| f.downgrade());
        let lang = crate::language::language(cx);
        let field = cx.new(|cx| {
            TextField::entry(
                lang.text(
                    "搜索页面、设备、插件或设置",
                    "Search pages, devices, plugins or settings",
                ),
                256,
                cx,
            )
            .preserve_on_escape()
        });
        let watch = cx.observe(&field, |this, field, cx| {
            if this.palette.as_ref().is_some_and(|p| {
                p.field == field && p.query.as_deref() != field.read(cx).valid_text()
            }) {
                this.refresh_palette(cx);
            }
        });
        self.search_notice = None;
        field.focus_handle(cx).focus(window, cx);
        self.palette = Some(Palette {
            field,
            previous,
            _watch: watch,
            scroll: UniformListScrollHandle::new(),
            results: Results::default(),
            generation: RequestId::new(),
            painted: false,
            query: None,
        });
        self.refresh_palette(cx);
    }

    pub(crate) fn refresh_palette(&mut self, cx: &mut Context<Self>) {
        let Some(search) = &mut self.palette else {
            return;
        };
        let query = search.field.read(cx).valid_text();
        let library = self.live.snapshot.as_ref().map(|s| s.plugins.as_ref());
        #[cfg(windows)]
        let system = self.controls.is_some();
        #[cfg(not(windows))]
        let system = false;
        let rename = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| !s.name_overridden);
        let mut results = query
            .map(|q| {
                Results::find(
                    q,
                    &self.devices,
                    &self.installed.index,
                    library,
                    SettingsAccess {
                        system,
                        rename,
                        retention: library.is_some_and(|lib| lib.ready)
                            && !self.live.recovery.plugins_paused(),
                    },
                )
            })
            .unwrap_or_default();
        if query == search.query.as_deref() {
            results.preserve(&search.results);
        }
        search.query = query.map(str::to_owned);
        search.results = results;
        search.generation = RequestId::new();
        search.painted = false;
        search.scroll_to_selection();
        cx.notify();
    }

    pub(crate) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.palette.take() else {
            return;
        };
        if !self.can_search() && !search.field.focus_handle(cx).is_focused(window) {
            // An incoming prompt already took focus.
            cx.notify();
            return;
        }
        if self.can_search()
            && let Some(previous) = search.previous.and_then(|f| f.upgrade())
        {
            previous.focus(window, cx);
        } else {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn pick_result(
        &mut self,
        generation: RequestId,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(search) = &self.palette else { return };
        if search.generation != generation
            || !search.painted
            || search.field.read(cx).valid_text() != search.query.as_deref()
            || !self.can_search()
        {
            return;
        }
        let Some(hit) = search.results.hits.get(index) else {
            return;
        };
        let target = hit.target.clone();
        self.palette = None;
        self.follow_target(target, window, cx);
    }

    pub(crate) fn clear_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.palette {
            search
                .field
                .update(cx, |field, cx| field.reset_entry("", cx));
            search.field.focus_handle(cx).focus(window, cx);
        }
    }

    pub(super) fn palette_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(search) = &mut self.palette else {
            return;
        };
        if search.field.read(cx).composing() {
            return;
        }
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" if !event.is_held => self.close_palette(window, cx),
            "enter" if !event.is_held => {
                let generation = search.generation;
                if let Some(index) = search.results.active {
                    self.pick_result(generation, index, window, cx);
                }
            }
            "down" | "up" | "tab" => {
                let forward = key.key == "down" || (key.key == "tab" && !key.modifiers.shift);
                search.results.step(forward);
                search.scroll_to_selection();
                search.field.focus_handle(cx).focus(window, cx);
                cx.notify();
            }
            "backspace" if key.modifiers.secondary(cx) => self.clear_palette(window, cx),
            "f5" if !event.is_held => self.retry_palette(window, cx),
            _ => (),
        }
    }

    pub(crate) fn retry_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.palette
            && self.can_search()
            && !self.plugins.busy()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.error.is_some())
        {
            search.field.focus_handle(cx).focus(window, cx);
            self.plugin_command(synra_host::PluginAction::Refresh, cx);
        }
    }
}
