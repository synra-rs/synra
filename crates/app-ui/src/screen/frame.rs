//! Shared page title and compact master/detail navigation.
use super::*;
use crate::workspace::actions::OpenSearch;

impl Workspace {
    pub(crate) fn showing_device(&self) -> bool {
        self.page == Page::Devices
            && self
                .device_detail
                .is_some_and(|id| self.devices.is_selected(id))
    }

    pub(crate) fn showing_plugin(&self) -> bool {
        self.page == Page::Plugins
            && self.live.snapshot.as_ref().is_some_and(|s| {
                self.installed
                    .index
                    .current(&s.plugins)
                    .is_some_and(|card| self.plugin_detail_key.as_ref() == Some(&card.key))
            })
    }

    fn can_return_to_list(&self) -> bool {
        if !self.layout.compact {
            return false;
        }
        if self.showing_device() {
            return true;
        }
        self.page == Page::Plugins
            && (self.showing_plugin() || self.plugins.discovering())
            && !self.plugins.busy()
            && self.plugins.draft.is_none()
            && self.plugins.confirm.is_none()
            && self.plugins.inspection.is_none()
            && self.plugins.choosing.is_none()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.review.is_none())
    }

    pub(crate) fn back_to_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_return_to_list() {
            return false;
        }
        if self.page == Page::Devices {
            self.device_detail = None;
            self.list_focus.focus(window, cx);
            self.copied = None;
        } else {
            self.plugin_detail_key = None;
            self.plugins.show_installed();
            self.installed.list.focus(window, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn heading(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let compact = self.layout.compact;
        let height = if self.layout.short {
            44.
        } else if compact {
            54.
        } else if self.layout.height < 690. {
            62.
        } else {
            82.
        };
        let back = self.can_return_to_list();
        let search = compact && self.can_search() && !self.plugins.busy();
        row()
            .flex_none()
            .h(px(height))
            .gap(px(10.))
            .when(back, |bar| {
                bar.child(
                    ui.icon_button(
                        "back-to-list",
                        lang.text("返回列表", "Back to list"),
                        div().child(art::Icon::Back.draw(20., ui.ink)),
                    )
                    .h(px(44.))
                    .w(px(44.))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.back_to_list(w, cx);
                    })),
                )
            })
            .when(compact && !back && self.page == Page::Home, |bar| {
                bar.child(art::logo(26.))
            })
            .child(
                title(ui, self.page.label(lang))
                    .text_size(px(if compact { 22. } else { 30. }))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .when(compact && self.page == Page::Home, |el| {
                        el.when_some(self.live.snapshot.as_ref(), |el, snap| {
                            el.child(ui.caption(snap.local_name.clone()).truncate())
                        })
                    }),
            )
            .children(self.pointer_banner(cx))
            .when(search, |bar| {
                bar.child(
                    ui.icon_button(
                        "compact-search",
                        lang.text("全局搜索", "Global search"),
                        div().child(art::Icon::Search.draw(20., ui.muted)),
                    )
                    .h(px(44.))
                    .w(px(44.))
                    .on_click(cx.listener(|this, _, w, cx| this.search_action(&OpenSearch, w, cx))),
                )
            })
    }
}
