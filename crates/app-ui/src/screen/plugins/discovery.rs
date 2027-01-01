use super::*;
use std::collections::HashSet;

impl Workspace {
    pub(super) fn discovery(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let browser = self.plugins.discover.as_ref().unwrap();
        let configured = library.sources.text().is_some_and(|v| !v.is_empty());
        let busy = self.plugins.busy() || browser.pending();
        let query = browser.field.read(cx).valid_text();
        let label = if !configured {
            lang.text("配置来源", "Add source")
        } else if browser.pending() {
            lang.text("搜索中…", "Searching…")
        } else {
            lang.text("搜索", "Search")
        };
        let enabled = !busy && query.is_some();
        let hint = if !configured {
            lang.text(
                "还没有插件来源。保存来源后会返回这里，保留你的查询。",
                "Add a source to search. Your query will be here when you return.",
            )
        } else if library.sources.supports_keywords() {
            lang.text(
                "按关键词或完整 ID 搜索，留空浏览。查询会发给配置的来源。",
                "Search by keyword or full ID, or leave blank to browse. Configured sources receive your query.",
            )
        } else {
            lang.text(
                "静态来源只支持完整插件 ID，例如 @acme/note。",
                "Static sources require a full plugin ID such as @acme/note.",
            )
        };
        let style = if enabled {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Disabled
        };
        let search = ui
            .button("search-plugins", label, style)
            .when(enabled, |el| {
                el.on_click(cx.listener(|this, _, w, cx| this.search_plugins(false, w, cx)))
            });
        let mut body = column()
            .min_h_0()
            .flex_1()
            .gap(px(12.))
            .child(title(ui, lang.text("发现插件", "Discover plugins")))
            .child(ui.caption(hint))
            .child(
                row()
                    .gap(px(8.))
                    .child(div().min_w_0().flex_1().child(browser.field.clone()))
                    .child(search),
            );
        if browser.failed {
            body = body.child(
                ui.text(lang.text(
                    "未找到插件或来源不可用，请检查查询和来源后重试。",
                    "No match or source unavailable. Check the query and sources and try again.",
                ))
                .text_color(rgb(ui.warn)),
            );
        }
        let Some(page) = browser.current(&library.sources, cx) else {
            return body;
        };
        let installed: HashSet<_> = library
            .installed
            .iter()
            .map(|p| p.key.id.as_str())
            .collect();
        let mut rows: Vec<_> = page
            .items()
            .iter()
            .enumerate()
            .filter(|(_, item)| !browser.uninstalled || !installed.contains(item.id()))
            .collect();
        if browser.by_name {
            rows.sort_by_key(|(_, item)| item.id())
        }
        body = body
            .child(ui.caption(page.source().to_owned()).truncate())
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        ui.button(
                            "uninstalled",
                            lang.text("仅未安装", "Not installed"),
                            option(browser.uninstalled),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(browser) = &mut this.plugins.discover {
                                browser.uninstalled = !browser.uninstalled;
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        ui.button(
                            "sort-id",
                            lang.text("按 ID 排序", "Sort by ID"),
                            option(browser.by_name),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(browser) = &mut this.plugins.discover {
                                browser.by_name = !browser.by_name;
                            }
                            cx.notify();
                        })),
                    ),
            );
        let results = column()
            .id("discovered")
            .track_scroll(&self.plugins.scroll)
            .gap(px(10.))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(rows.is_empty(), |list| {
                list.child(ui.text(lang.text("没有匹配的插件", "No matching plugins")))
            })
            .children(rows.into_iter().map(|(index, item)| {
                let mut result = row()
                    .flex_none()
                    .gap(px(8.))
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(rgb(ui.raised))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                ui.text(item.id().to_owned())
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(ui.caption(item.version().to_owned()).truncate()),
                    );
                if installed.contains(item.id()) {
                    result =
                        result.child(ui.status(lang.text("已安装", "Installed"), Tone::Neutral));
                } else {
                    let page = page.clone();
                    result = result.child(
                        ui.button(
                            format!("review-{}", item.id()),
                            lang.text("下载审核", "Download for review"),
                            if busy {
                                ButtonStyle::Disabled
                            } else {
                                ButtonStyle::Selected
                            },
                        )
                        .aria_label(format!(
                            "{} {} {}",
                            lang.text("下载审核", "Download for review"),
                            item.id(),
                            item.version()
                        ))
                        .when(!busy, |el| {
                            el.on_click(cx.listener(move |this, _, w, cx| {
                                this.download_listing(&page, index, w, cx)
                            }))
                        }),
                    );
                }
                focus_row(
                    &self.plugins.scroll,
                    format!("result-{}", item.id()),
                    result,
                )
            }))
            .when(page.has_more() && !busy, |list| {
                list.child(focus_row(
                    &self.plugins.scroll,
                    "discover-next",
                    row().flex_none().child(
                        ui.button(
                            "more-plugins",
                            lang.text("加载更多", "Load more"),
                            ButtonStyle::Quiet,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.search_plugins(true, w, cx))),
                    ),
                ))
            });
        body.child(results)
    }
}
