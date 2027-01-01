//! Window-scoped navigation. Only rows in the visible range allocate display strings.
use super::*;
use crate::model::search::Target;
use gpui::{Role, rgba, uniform_list};

impl Workspace {
    pub(super) fn search_overlay(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let palette = self.palette.as_ref().unwrap();
        let count = palette.results.hits.len();
        let has_error = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| s.plugins.error.is_some());
        let list = uniform_list(
            "global-hits",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.search_hit(i, cx)).collect()
            }),
        )
        .track_scroll(&palette.scroll)
        .size_full();

        let clear = ui
            .button(
                "clear-query",
                lang.text("清空", "Clear"),
                ButtonStyle::Quiet,
            )
            .tab_stop(false)
            .on_click(cx.listener(|this, _, w, cx| this.clear_palette(w, cx)));
        let close = ui
            .button(
                "close-search",
                if self.layout.compact {
                    lang.text("关闭", "Close")
                } else {
                    "Esc"
                },
                ButtonStyle::Quiet,
            )
            .tab_stop(false)
            .aria_label(lang.text("关闭搜索", "Close search"))
            .on_click(cx.listener(|this, _, w, cx| this.close_palette(w, cx)));
        // Keep the query field stationary when narrowing an initially long list.
        let extra = if has_error { 46. } else { 0. };
        let height = 122. + 56. * count.clamp(1, 6) as f32 + extra;
        let mut body = panel(ui)
            .w(self.layout.modal_width(606.))
            .h(px(height.min((self.layout.height - 32.).max(100.))))
            .p(px(18.))
            .gap(px(12.))
            .shadow_lg()
            .child(
                row()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(palette.field.clone()))
                    .child(clear)
                    .child(close),
            );
        if has_error {
            let retry = ui
                .button(
                    "retry-search",
                    lang.text("重试  F5", "Retry  F5"),
                    ButtonStyle::Selected,
                )
                .tab_stop(false)
                .on_click(cx.listener(|this, _, w, cx| this.retry_palette(w, cx)));
            body = body.child(
                row()
                    .justify_between()
                    .child(
                        ui.caption(
                            lang.text("已安装插件暂时不可用", "Installed plugins unavailable"),
                        )
                        .text_color(rgb(ui.warn)),
                    )
                    .child(retry),
            );
        }
        let results = div()
            .id("search-results")
            .role(Role::ListBox)
            .aria_label(lang.text("搜索结果", "Search results"))
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(count > 0, |el| el.child(list))
            .when(count == 0, |el| {
                let caption = if palette.field.read(cx).composing() {
                    lang.text("正在输入…", "Composing…")
                } else {
                    lang.text("没有匹配结果", "No matching results")
                };
                el.flex()
                    .items_center()
                    .justify_center()
                    .child(ui.text(caption))
            });
        let hint = if count > 0 && palette.results.active.is_none() {
            lang.text(
                "结果已变化，请重新选择",
                "Results changed. Select a result.",
            )
        } else {
            lang.text(
                "↑ ↓  选择      Enter  前往      Esc  关闭",
                "↑ ↓  Select      Enter  Go to      Esc  Close",
            )
        };
        body = body.child(results).child(
            row()
                .justify_between()
                .child(ui.caption(hint))
                .child(ui.caption(crate::localized!(lang, "{count} 项", "Results · {count}"))),
        );
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_start()
            .pt(px(if self.layout.compact { 12. } else { 80. }))
            .justify_center()
            .child(
                div()
                    .id("search-background")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x09071499))
                    .occlude()
                    .on_click(cx.listener(|this, _, w, cx| this.close_palette(w, cx))),
            )
            .child(body.occlude())
    }

    fn search_hit(&self, index: usize, cx: &mut Context<Self>) -> Option<Div> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let palette = self.palette.as_ref()?;
        let hit = palette.results.hits.get(index)?;
        let (name, detail) = match &hit.target {
            Target::Device(id) => {
                let device = self
                    .devices
                    .source(hit.row)
                    .filter(|d| d.device_id == *id)?;
                let state = if device.blocked {
                    lang.text("已屏蔽", "Blocked")
                } else if device.online {
                    lang.text("在线", "Online")
                } else {
                    lang.text("离线", "Offline")
                };
                (
                    device.display_name.clone(),
                    Some(format!("{} · {state} · {id}", device.platform)),
                )
            }
            Target::Plugin(key) => {
                let card = self
                    .live
                    .snapshot
                    .as_ref()?
                    .plugins
                    .installed
                    .get(hit.row)
                    .filter(|c| c.key == *key)?;
                (
                    card.title.clone(),
                    Some(format!("{} · v{}", key.id, card.version)),
                )
            }
            target => (target.label(lang).to_owned(), None),
        };
        let selected = palette.results.active == Some(index);
        let group = hit.target.group(lang);
        let generation = palette.generation;
        let item = row()
            .id(format!("global-hit-{generation}-{index}"))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .aria_label(format!(
                "{group} · {name} {}",
                detail.as_deref().unwrap_or_default()
            ))
            .size_full()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(9.))
            .cursor_pointer()
            .when(selected, |el| {
                el.bg(rgb(ui.selected)).aria_active_descendant()
            })
            .when(!selected, |el| el.hover(|s| s.bg(rgb(ui.row_hover))))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(ui.text(name).font_weight(FontWeight::SEMIBOLD).truncate())
                    .when_some(detail, |el, text| el.child(ui.caption(text).truncate())),
            )
            .child(ui.caption(group).text_color(rgb(ui.lilac)))
            .on_click(
                cx.listener(move |this, _, w, cx| this.pick_result(generation, index, w, cx)),
            );
        Some(div().h(px(56.)).pb(px(4.)).child(item))
    }
}
