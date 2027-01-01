//! Mirror the Tauri sidebar and collapse it to an icon rail on smaller windows.
use super::*;
use crate::art::Icon;
use gpui::{Role, Stateful};

impl Page {
    pub(super) fn label(self, lang: synra_host::Language) -> &'static str {
        match self {
            Page::Home => lang.text("首页", "Home"),
            Page::Devices => lang.text("设备", "Devices"),
            Page::Plugins => lang.text("插件", "Plugins"),
            Page::Settings => lang.text("设置", "Settings"),
            Page::Preview => lang.text("插件预览", "Preview"),
        }
    }
}

fn control(
    id: &'static str,
    label: &str,
    ui: &Palette,
    enabled: bool,
    selected: bool,
) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .relative()
        .h(px(42.))
        .gap(px(11.))
        .px(px(12.))
        .flex_none()
        .rounded(px(8.))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(enabled, |el| {
            el.focusable()
                .tab_stop(true)
                .cursor_pointer()
                .hover(|s| {
                    s.bg(rgb(if selected {
                        ui.selected_hover
                    } else {
                        ui.raised
                    }))
                })
                .active(|s| s.bg(rgb(ui.selected)))
                .focus_visible(|s| s.border_color(rgb(ui.primary)))
        })
        .when(!enabled, |el| el.opacity(0.55))
}

impl Workspace {
    pub(super) fn sidebar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let compact = self.layout.compact;
        let rail = width < 1000. && !compact;
        let live = matches!(self.source, crate::Source::Live(..));
        let sample = matches!(self.source, crate::Source::Local(Catalog::Sample(_)));
        let pending = self.live.snapshot.as_ref().map_or(0, |s| {
            s.transfers
                .iter()
                .filter(|row| row.status.awaiting())
                .count()
                + usize::from(s.approval.is_some())
        });
        let mut sidebar = column()
            .w(px(if rail {
                80.
            } else if width < 1100. {
                194.
            } else {
                224.
            }))
            .flex_none()
            .h_full()
            .px(px(14.))
            .py(px(20.))
            .bg(rgb(ui.surface))
            .border_r_1()
            .border_color(rgb(ui.line))
            .child(
                row()
                    .px(px(10.))
                    .h(px(38.))
                    .gap(px(10.))
                    .mb(px(16.))
                    .when(rail, |el| el.justify_center())
                    .child(art::logo(24.))
                    .when(!rail, |el| {
                        el.child(
                            ui.text("Synra")
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(19.)),
                        )
                    }),
            );
        if compact {
            sidebar = row()
                .w_full()
                .flex_none()
                .px(px(8.))
                .py(px(4.))
                .gap(px(4.))
                .bg(rgb(ui.surface))
                .border_t_1()
                .border_color(rgb(ui.line));
        }
        if live && !compact {
            let enabled = self.can_search() && !self.plugins.busy();
            sidebar = sidebar.child(
                control(
                    "search-everywhere",
                    lang.text("全局搜索", "Global search"),
                    ui,
                    enabled,
                    false,
                )
                .mb(px(16.))
                .h(px(38.))
                .when(rail, |el| el.justify_center())
                .child(Icon::Search.draw(18., ui.muted))
                .when(!rail, |el| {
                    el.border_color(rgb(ui.line))
                        .child(ui.text(lang.text("搜索", "Search")).flex_1())
                        .child(
                            ui.caption(if cfg!(target_os = "macos") {
                                "⌘ K"
                            } else {
                                "Ctrl K"
                            })
                            .text_size(px(12.)),
                        )
                })
                .when(enabled, |el| {
                    el.on_click(cx.listener(|this, _, w, cx| {
                        this.search_action(&crate::workspace::actions::OpenSearch, w, cx)
                    }))
                }),
            );
        }
        for (page, id, icon, visible) in [
            (Page::Home, "home", Icon::Home, live),
            (Page::Devices, "devices", Icon::Devices, true),
            (Page::Plugins, "plugins", Icon::Plugins, live),
            (Page::Settings, "settings", Icon::Settings, live),
            (Page::Preview, "preview", Icon::Plugins, sample),
        ] {
            if !visible {
                continue;
            }
            let label = page.label(lang);
            let selected = self.page == page;
            let color = if selected { ui.lilac } else { ui.muted };
            let mut entry = control(id, label, ui, true, selected)
                .mb(px(4.))
                .when(rail, |el| el.justify_center())
                .when(selected && !compact, |el| {
                    el.bg(rgb(ui.selected)).child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(10.))
                            .w(px(3.))
                            .h(px(20.))
                            .rounded_full()
                            .bg(rgb(ui.primary_deep)),
                    )
                })
                .when(compact, |el| {
                    el.flex_1()
                        .min_w_0()
                        .mb_0()
                        .px_0()
                        .justify_center()
                        .gap(px(3.))
                        .h(px(if self.layout.short { 40. } else { 54. }))
                        .when(!self.layout.short, |el| el.flex_col())
                        .when(selected, |el| el.bg(rgb(ui.selected)))
                        .aria_selected(selected)
                })
                .child(icon.draw(20., color))
                .when(!rail, |el| {
                    el.child(
                        ui.text(label)
                            .text_size(px(if compact { 12. } else { 15. }))
                            .text_color(rgb(color))
                            .font_weight(if selected {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            }),
                    )
                })
                .on_click(cx.listener(move |this, _, w, cx| this.navigate(page, w, cx)));
            entry = match page {
                Page::Home => entry.track_focus(&self.home_focus),
                Page::Plugins => entry.track_focus(&self.plugin_focus),
                Page::Settings => entry.track_focus(&self.settings_focus),
                Page::Preview => entry.track_focus(&self.preview_focus),
                Page::Devices => entry,
            };
            if page == Page::Home && pending > 0 {
                entry = entry
                    .aria_label(crate::localized!(
                        lang,
                        "首页 · {pending} 待确认",
                        "Home · {pending} pending"
                    ))
                    .child(
                        row()
                            .absolute()
                            .right(px(5.))
                            .top(px(if rail { 1. } else { 10. }))
                            .rounded_full()
                            .px(px(6.))
                            .bg(rgb(ui.primary))
                            .child(
                                ui.text(pending.to_string())
                                    .text_color(rgb(ui.on_primary))
                                    .text_size(px(12.)),
                            ),
                    );
            }
            sidebar = sidebar.child(entry);
        }
        if compact {
            return sidebar;
        }
        let status = match &self.source {
            crate::Source::Local(Catalog::Sample(_)) => lang.text("演示数据", "Demo"),
            crate::Source::Local(_) => lang.text("只读快照", "Read-only snapshot"),
            crate::Source::Live(..) if self.live.starting => lang.text("正在启动", "Starting"),
            crate::Source::Live(..) if self.live.snapshot.is_none() => {
                lang.text("启动失败", "Startup failed")
            }
            crate::Source::Live(config, _) if config.network == synra_host::Network::Loopback => {
                lang.text("本机回环", "Loopback")
            }
            crate::Source::Live(..) => lang.text("局域网", "LAN"),
        };
        let name = self.live.snapshot.as_ref().map(|s| s.local_name.clone());
        sidebar.child(div().flex_1()).child(
            row()
                .border_t_1()
                .border_color(rgb(ui.line))
                .pt(px(16.))
                .px(px(8.))
                .gap(px(10.))
                .when(rail, |el| el.justify_center())
                .child(Icon::Laptop.draw(22., ui.lilac))
                .when(!rail, |el| {
                    el.child(
                        column()
                            .min_w_0()
                            .gap(px(3.))
                            .when_some(name, |el, name| {
                                el.child(ui.text(name).font_weight(FontWeight::SEMIBOLD).truncate())
                            })
                            .child(ui.caption(status)),
                    )
                }),
        )
    }
}
