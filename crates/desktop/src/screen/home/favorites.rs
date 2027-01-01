use super::*;
use synra_host::{PluginCard, PluginLibrary};

impl Workspace {
    pub(super) fn favorites(
        &self,
        library: &PluginLibrary,
        short: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let size = if short { 1 } else { 2 };
        let total = self.home_model.favorite_count();
        let pages = total.div_ceil(size);
        let (page, indices) = self.home_model.favorite_page(size);
        let mut controls = row().gap(px(4.));
        if page > 0 {
            controls = controls.child(
                ui.button("favorites-back", "‹", ButtonStyle::Quiet)
                    .aria_label(lang.text("上一页收藏", "Previous favorites"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.home_model.show_favorites((page - 1) * size);
                        this.focus_page(w, cx);
                        cx.notify();
                    })),
            );
        }
        controls = controls.child(ui.caption(if pages > 1 {
            format!("{}/{pages}", page + 1)
        } else {
            total.to_string()
        }));
        if page + 1 < pages {
            controls = controls.child(
                ui.button("favorites-next", "›", ButtonStyle::Quiet)
                    .aria_label(lang.text("下一页收藏", "Next favorites"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.home_model.show_favorites((page + 1) * size);
                        this.focus_page(w, cx);
                        cx.notify();
                    })),
            );
        }
        let mut area = panel(ui).flex_1().p(px(18.)).gap(px(12.)).child(
            row()
                .justify_between()
                .child(
                    ui.text(lang.text("快捷操作", "Quick actions"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(18.))
                        .min_w_0()
                        .truncate(),
                )
                .child(controls.flex_none()),
        );
        if self.plugins.error.is_some() {
            area = area.child(
                ui.caption(lang.text(
                    "操作失败，请在插件页核对状态。",
                    "Operation failed. Check Plugins for details.",
                ))
                .text_color(rgb(ui.warn)),
            );
        }
        area.child(
            column()
                .id(("home-favorites", page))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap(px(10.))
                .children(
                    indices
                        .iter()
                        .filter_map(|&i| library.installed.get(i))
                        .filter(|card| card.has_view && card.favorite)
                        .map(|card| self.favorite_row(card, library.review.is_some(), cx)),
                ),
        )
    }

    fn favorite_row(&self, card: &PluginCard, reviewing: bool, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let key = card.key.clone();
        let can_open =
            card.active && card.approved && card.enabled && !self.live.recovery.plugins_paused();
        let label = if can_open {
            lang.text("打开", "Open")
        } else {
            lang.text("管理", "Manage")
        };
        let mut actions = row().gap(px(8.));
        if reviewing || self.plugins.busy() {
            actions = actions.child(ui.caption(if reviewing {
                lang.text("请先完成安装审核", "Finish package review first")
            } else {
                lang.text("处理中…", "Working…")
            }));
        } else {
            if !self.live.recovery.plugins_paused() {
                let pos = card.navigation.position.unwrap_or_default() as usize;
                for (earlier, arrow, hint) in [
                    (true, "↑", lang.text("上移", "Move up")),
                    (false, "↓", lang.text("下移", "Move down")),
                ] {
                    if (earlier && pos == 0)
                        || (!earlier && pos + 1 >= self.home_model.favorite_count())
                    {
                        continue;
                    }
                    let target = key.clone();
                    actions = actions.child(
                        ui.button(
                            format!("move-{earlier}-{}", key.id),
                            arrow,
                            ButtonStyle::Quiet,
                        )
                        .aria_label(format!("{hint} · {}", card.title))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.focus_page(w, cx);
                            this.plugin_command(
                                synra_host::PluginAction::MoveFavorite {
                                    key: target.clone(),
                                    earlier,
                                },
                                cx,
                            );
                        })),
                    );
                }
                let target = key.clone();
                let remove = lang.text("取消收藏", "Unpin");
                actions =
                    actions.child(
                        ui.favorite(
                            format!("unpin-{}", key.id),
                            format!("{remove} · {} · {}", card.title, key.id),
                            true,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.favorite_action(&target, true, w, cx)
                        })),
                    );
            }
            actions = actions.child(div().flex_1()).child(
                ui.button(
                    format!("favorite-{}-{}", key.id, key.revision),
                    label,
                    ButtonStyle::Selected,
                )
                .aria_label(format!("{label} · {} · {}", card.title, key.id))
                .on_click(
                    cx.listener(move |this, _, w, cx| this.favorite_action(&key, false, w, cx)),
                ),
            );
        }
        let (title, source) = match &card.navigation.home {
            Some(entry) => (
                crate::screen::shortcut_label(entry),
                format!("{} · {}", card.title, card.key.id),
            ),
            None => (card.title.clone(), card.key.id.to_string()),
        };
        column()
            .gap(px(8.))
            .p(px(12.))
            .flex_none()
            .rounded(px(12.))
            .bg(rgb(ui.raised))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        ui.text(title)
                            .font_weight(FontWeight::SEMIBOLD)
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                    )
                    .child(plugins::state(lang, ui, card).flex_none()),
            )
            .child(ui.caption(source).truncate())
            .child(actions)
    }
}
