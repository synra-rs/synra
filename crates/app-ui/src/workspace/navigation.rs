use gpui::{Context, Focusable, KeyDownEvent, Window};

use super::{Preview, Source, Workspace};
use synra_host::Catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Devices,
    Plugins,
    Settings,
    Preview,
}

impl Workspace {
    pub(crate) fn focus_page(&self, window: &mut Window, cx: &mut gpui::App) {
        match self.page {
            Page::Home => self.home_focus.focus(window, cx),
            Page::Settings => self.settings_focus.focus(window, cx),
            Page::Plugins => self.plugin_focus.focus(window, cx),
            // Empty results replace the list with a non-focusable message.
            Page::Devices if self.layout.compact && !self.devices.is_empty() => {
                self.list_focus.focus(window, cx)
            }
            Page::Devices => self.field.focus_handle(cx).focus(window, cx),
            Page::Preview => self.preview_focus.focus(window, cx),
        }
    }

    pub(crate) fn navigate(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let eligible = match page {
            Page::Home | Page::Plugins | Page::Settings => matches!(self.source, Source::Live(..)),
            Page::Devices => true,
            Page::Preview => matches!(self.source, Source::Local(Catalog::Sample(_))),
        };
        if !eligible || self.page == page {
            return;
        }
        if self.page == Page::Settings
            && !self.leave_settings(crate::model::search::Target::Page(page), cx)
        {
            return;
        }
        self.enter_page(page, window, cx);
    }

    // The caller has resolved any pending edits, including same-page deep links.
    pub(super) fn enter_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.search_notice = None;
        self.live.approval.clear();
        self.page = page;
        self.device_detail = None;
        self.plugin_detail_key = None;
        self.plugins.clear_draft();
        self.live.confirm = None;
        self.preview = (page == Page::Preview).then(|| Preview::new(crate::language::language(cx)));
        self.focus_page(window, cx);
        cx.notify();
    }

    fn reading_pane(&self, window: &Window) -> Option<&gpui::ScrollHandle> {
        match self.page {
            Page::Plugins if !self.installed.list.is_focused(window) => Some(
                self.plugins
                    .outgoing_scroll()
                    .unwrap_or(&self.plugins.scroll),
            ),
            Page::Settings if self.settings.diagnostics.is_none() => Some(&self.settings.scroll),
            _ => None,
        }
    }

    // Capture before an editor or a modal consumes Escape. Keep focus inside
    // the active layer while stopping remote input.
    pub(crate) fn emergency_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape"
            && (event.is_held
                || self.stop_remote_pointer(cx)
                || (self.live.incoming.is_none()
                    && self.live.confirm.is_none()
                    && self.settings.event.is_none()
                    && self.palette.is_none()
                    && (synra_ui::dismiss_menu(window, cx) || self.activity_open.replace(false))))
        {
            cx.notify();
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    pub(crate) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if self.live.incoming.is_some() || self.settings.event.is_some() {
            cx.stop_propagation();
            return;
        }
        if self.live.confirm.is_some() {
            self.device_dialog_key(event, window, cx);
            return;
        }
        if self.palette.is_some() {
            self.palette_key(event, window, cx);
            cx.stop_propagation();
            return;
        }
        let devices = self.page == Page::Devices;
        let searching = self.page == Page::Plugins
            && self
                .plugins
                .discover
                .as_ref()
                .is_some_and(|b| b.open && b.field.focus_handle(cx).is_focused(window))
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.review.is_none());
        if self.composing(window, cx) {
            return;
        }
        if !event.is_held
            && key.key == "/"
            && key.modifiers == gpui::Modifiers::default()
            && !self.typing(window, cx)
            && self.can_search()
        {
            self.search_action(&super::actions::OpenSearch, window, cx);
            cx.stop_propagation();
            return;
        }
        if key.key == "escape" {
            if !event.is_held {
                self.back(event, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.page == Page::Plugins && self.plugin_search_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        match key.key.as_str() {
            "enter" if key.modifiers.secondary(cx) && self.settings.diagnostics.is_some() => {
                if !event.is_held
                    && let Some(log) = &self.settings.diagnostics
                {
                    log.update(cx, |panel, cx| panel.inspect_current(cx));
                }
            }
            "enter"
                if devices
                    && self.layout.compact
                    && !event.is_held
                    && (self.list_focus.is_focused(window)
                        || self.field.focus_handle(cx).is_focused(window))
                    && let Some(card) = self.devices.current() =>
            {
                self.device_detail = Some(card.device_id);
                self.copy_focus.focus(window, cx);
                cx.notify();
            }
            "enter" if searching && !event.is_held => self.search_plugins(false, window, cx),
            "f" if self.settings.diagnostics.is_some() && key.modifiers.secondary(cx) => {
                self.open_diagnostics(window, cx)
            }
            "tab" if key.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "f" if self.page != Page::Preview && key.modifiers.secondary(cx) => {
                self.device_detail = None;
                self.navigate(Page::Devices, window, cx);
                if self.page == Page::Devices {
                    self.field.focus_handle(cx).focus(window, cx)
                }
            }
            "1" if key.modifiers.secondary(cx) => self.navigate(Page::Home, window, cx),
            "2" if key.modifiers.secondary(cx) => self.navigate(Page::Devices, window, cx),
            "3" if key.modifiers.secondary(cx) => self.navigate(Page::Plugins, window, cx),
            "4" if key.modifiers.secondary(cx) => self.navigate(Page::Settings, window, cx),

            "home" | "end" | "pageup" | "pagedown"
                if key.modifiers == gpui::Modifiers::default()
                    && !self.typing(window, cx)
                    && let Some(scroll) = self.reading_pane(window) =>
            {
                crate::viewport::read_page(scroll, &key.key, window)
            }
            "home" | "end" | "pageup" | "pagedown"
                if devices
                    && self.list_focus.is_focused(window)
                    && key.modifiers == gpui::Modifiers::default() =>
            {
                let full_rows = self
                    .scroll
                    .0
                    .borrow()
                    .last_item_size
                    .map(|size| (f32::from(size.item.height) / crate::screen::ROW_HEIGHT) as isize)
                    .unwrap_or(1)
                    .max(1);
                match key.key.as_str() {
                    "home" => self.devices.select_index(0),
                    "end" => self.devices.select_index(usize::MAX),
                    "pageup" => self.devices.step(-full_rows),
                    _ => self.devices.step(full_rows),
                };
                self.show_selection();
                cx.notify();
            }
            "down" | "up"
                if devices
                    && (self.field.focus_handle(cx).is_focused(window)
                        || self.list_focus.is_focused(window)) =>
            {
                let step = if key.key == "down" { 1 } else { -1 };
                if self.devices.step(step).is_some() {
                    self.show_selection();
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
