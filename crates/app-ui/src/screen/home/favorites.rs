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
        let area = column().flex_none().gap(px(14.)).child(
            row()
                .gap(px(10.))
                .child(
                    ui.readable("favorites-title", lang.text("我的收藏", "Favorites"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(18.))
                        .min_w_0()
                        .truncate(),
                )
                .child(controls.flex_none()),
        );
        area.child(
            row()
                .items_start()
                .id(("home-favorites", page))
                .flex_none()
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
        let name = card
            .navigation
            .home
            .as_ref()
            .map_or_else(|| card.title.clone(), |entry| entry.title.clone());
        let source = if card.navigation.home.is_some() {
            card.title.clone()
        } else {
            card.key.id.to_string()
        };
        let mut actions = row()
            .gap(px(4.))
            .min_h(px(44.))
            .child(
                card.navigation
                    .home
                    .as_ref()
                    .map(|a| art::Icon::from(a.icon))
                    .unwrap_or(art::Icon::Plugins)
                    .draw(23., ui.lilac),
            )
            .child(div().flex_1());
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
        }
        let enabled = !reviewing && !self.plugins.busy();
        let accessible = if name == card.title {
            format!("{label} · {name} · {}", key.id)
        } else {
            format!("{label} · {name} · {} · {}", card.title, key.id)
        };
        let title = ui
            .text(name)
            .truncate()
            .text_size(px(20.))
            .font_weight(FontWeight::SEMIBOLD);
        let tile = ui
            .row_button(
                format!("favorite-{}-{}", key.id, key.revision),
                accessible,
                column()
                    .relative()
                    .min_h(px(96.))
                    .w_full()
                    .justify_end()
                    .gap(px(6.))
                    .p_4()
                    .child(title)
                    .child(
                        row()
                            .gap_2()
                            .child(ui.caption(source).flex_1().min_w_0().truncate())
                            .when(!can_open, |el| el.child(plugins::state(lang, ui, card)))
                            .child(art::Icon::Forward.draw(16., ui.muted)),
                    ),
                enabled,
            )
            .on_click(cx.listener(move |this, _, w, cx| this.favorite_action(&key, false, w, cx)));
        // Separate sibling hit targets. Reordering or unpinning must never open the guest.
        column()
            .flex_1()
            .min_w_0()
            .max_w(px(398.))
            .hover(|style| style.bg(rgb(ui.row_hover)))
            .min_h(px(152.))
            .bg(rgb(ui.surface))
            .rounded_lg()
            .child(div().pt_2().pr_2().pl_4().child(actions))
            .child(tile)
    }
}
