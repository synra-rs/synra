use super::*;
use crate::model::installed::Filter;
use gpui::{Role, uniform_list};

impl Workspace {
    pub(super) fn plugin_list(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let busy = self.plugins.busy();
        let discovering = self.plugins.discovering();
        let total = library.installed.len();
        let count = self.installed.index.len();
        let summary = if count == total {
            crate::localized!(lang, "已安装 {total} 个", "{total} installed")
        } else {
            crate::localized!(lang, "{count} / {total} 个", "{count} of {total}")
        };
        let short = self.layout.short;
        let mut area = panel(ui)
            .when_else(
                self.layout.compact,
                |el| el.flex_1().min_w_0(),
                |el| el.w(px(300.)).flex_none(),
            )
            .p(px(if short { 6. } else { 18. }))
            .gap(px(if short { 4. } else { 12. }))
            .when(!short, |area| {
                area.child(
                    row()
                        .justify_between()
                        .child(ui.section_heading(lang.text("插件库", "Library")))
                        .child(ui.caption(summary)),
                )
            });
        if !library.ready {
            return area;
        }
        if let Some(review) = &library.review {
            return area
                .child(art::Icon::Plugins.tile(ui))
                .child(ui.section_heading(if review.previous.is_some() {
                    lang.text("覆盖审核", "Review replacement")
                } else {
                    lang.text("安装审核", "Review installation")
                }))
                .child(ui.caption(lang.text(
                    "请核对来源、签名和权限。",
                    "Check the source, signature and permissions.",
                )));
        }

        if !self.live.recovery.plugins_paused() {
            let pick = ui
                .button(
                    "pick-package",
                    lang.text("＋ 本地安装", "＋ Install locally"),
                    if busy {
                        ButtonStyle::Disabled
                    } else {
                        ButtonStyle::Quiet
                    },
                )
                .on_click(cx.listener(|this, _, w, cx| this.choose_plugin(w, cx)));
            let toggle = ui
                .button(
                    "discover-plugins",
                    if discovering {
                        lang.text("返回已安装", "Installed")
                    } else {
                        lang.text("发现插件", "Discover")
                    },
                    if busy {
                        ButtonStyle::Disabled
                    } else {
                        ButtonStyle::Selected
                    },
                )
                .on_click(cx.listener(|this, _, w, cx| this.toggle_discovery(w, cx)));
            area = area.child(
                row()
                    .gap(px(6.))
                    .child(pick.flex_1())
                    .child(toggle)
                    .when(short && self.layout.width >= 560., |row| {
                        row.child(div().flex_1().child(self.installed.field.clone()))
                    }),
            );
        }
        if discovering && total == 0 {
            return area.child(ui.caption(lang.text(
                "也可以直接选择本地 .synra 包。",
                "You can also choose a local .synra package.",
            )));
        }
        if discovering {
            return area
                .child(ui.caption(lang.text(
                    "选择已安装插件可返回详情，当前查询会保留。",
                    "Select an installed plugin to see its details. Your search will be kept.",
                )))
                .child(self.installed_rows(cx));
        }
        area.when(
            !short || self.layout.width < 560. || self.live.recovery.plugins_paused(),
            |area| area.child(self.installed.field.clone()),
        )
        .child(self.installed_filters(cx))
        .child(self.installed_rows(cx))
        .when(!self.layout.compact, |el| {
            el.child(ui.caption(lang.text("Ctrl+F 搜索 · ↑↓ 选择", "Ctrl+F Search · ↑↓ Select")))
        })
    }

    fn installed_filters(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let filters = [
            (Filter::All, lang.text("全部", "All")),
            (Filter::Pending, lang.text("待授权", "Pending")),
            (Filter::Active, lang.text("运行中", "Active")),
        ];
        ui.choice_bar().children(filters.map(|(filter, label)| {
            ui.choice(
                label,
                label,
                self.installed.index.filter == filter,
                !self.plugins.busy(),
            )
            .flex_1()
            .on_click(cx.listener(move |this, _, w, cx| this.filter_installed(filter, w, cx)))
        }))
    }

    fn installed_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let len = self.installed.index.len();
        let enabled = !self.plugins.busy() && (len > 0 || !self.plugins.discovering());
        let list = uniform_list(
            "installed-plugins",
            len,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let Some(snapshot) = &this.live.snapshot else {
                    return Vec::new();
                };
                range
                    .filter_map(|i| {
                        this.installed
                            .index
                            .at(i, &snapshot.plugins)
                            .map(|card| this.installed_row(card, cx))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.installed.scroll)
        .size_full();
        div()
            .id("installed-list")
            .role(Role::ListBox)
            .aria_label(lang.text("已安装插件", "Installed plugins"))
            .when(enabled, |el| el.track_focus(&self.installed.list))
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(rgb(ui.surface))
            .focus_visible(|s| s.border_color(rgb(ui.primary)))
            .rounded(px(10.))
            .overflow_hidden()
            .when(len > 0, |el| el.child(list))
    }

    fn installed_row(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let key = card.key.clone();
        let selected =
            !self.plugins.discovering() && self.installed.index.selected(key.id.as_str());
        let (status, _) = state_label(lang, card);
        let label = format!("{} · {status} · {} · v{}", card.title, key.id, card.version);
        let item = ui
            .option_row(
                format!("plugin-{}", key.id),
                label,
                selected,
                !self.plugins.busy(),
            )
            .child(
                column()
                    .min_w_0()
                    .flex_1()
                    .gap(px(3.))
                    .child(
                        ui.text(card.title.clone())
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        ui.caption(
                            if self.live.snapshot.as_ref().is_some_and(|s| {
                                s.plugins
                                    .installed
                                    .iter()
                                    .any(|p| p.title == card.title && p.key != card.key)
                            }) {
                                key.id.to_string()
                            } else {
                                format!("v{}", card.version)
                            },
                        )
                        .truncate(),
                    ),
            )
            .child(state(lang, ui, card))
            .on_click(cx.listener(move |this, _, w, cx| this.select_installed(&key, w, cx)));
        div().h(px(64.)).pb(px(5.)).child(item)
    }

    pub(super) fn no_selection(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let empty = self.installed.index.len() == 0;
        let message = if empty {
            lang.text("没有匹配的插件", "No matching plugins")
        } else {
            lang.text("请从列表中选择插件", "Select a plugin from the list")
        };
        column()
            .flex_1()
            .justify_center()
            .items_center()
            .gap(px(14.))
            .child(title(ui, message))
            .when(empty && !self.plugins.busy(), |el| {
                el.child(
                    ui.button(
                        "reset-plugin-filter",
                        lang.text("清除筛选", "Clear filters"),
                        ButtonStyle::Selected,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.reset_installed(w, cx))),
                )
            })
    }
}
