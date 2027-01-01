use gpui::{Context, Window, div, list, prelude::*, px, rgb};
use synra_host::diagnostics::{Entry, Level};
use synra_ui::{ButtonStyle, column, palette::*, row};

use super::{
    Diagnostics,
    export::{elapsed, label},
};

fn choice(active: bool) -> ButtonStyle {
    if active {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Quiet
    }
}

impl Diagnostics {
    fn tools(&self, narrow: bool, short: bool, cx: &mut Context<Self>) -> gpui::Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let levels = [
            None,
            Some(Level::Info),
            Some(Level::Warning),
            Some(Level::Error),
        ];
        let search = div().min_w_0().flex_1().child(self.search.clone());
        let filters = row().gap(px(4.)).children(levels.map(|level| {
            let name = level.map_or(lang.text("全部", "All"), |level| label(level, lang));
            ui.button(
                format!("log-{level:?}"),
                name,
                choice(self.rows.level == level),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.refilter(level, cx)))
        }));
        let mut tools = row().gap(px(4.)).child(search);
        let filters = if narrow {
            Some(filters)
        } else {
            tools = tools.child(filters);
            None
        };
        let tools = tools
            .child(
                ui.button(
                    "pause-log",
                    if self.paused {
                        lang.text("继续", "Resume")
                    } else {
                        lang.text("暂停", "Pause")
                    },
                    choice(self.paused),
                )
                .px(px(6.))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_pause(cx))),
            )
            .child(
                ui.button(
                    "follow-log",
                    lang.text("跟随最新", "Follow latest"),
                    choice(self.following),
                )
                .px(px(6.))
                .on_click(cx.listener(|this, _, _, cx| this.follow(cx))),
            );
        column()
            .gap(px(if short { 2. } else { 6. }))
            .child(tools)
            .children(filters)
    }

    fn item(&self, entry: Entry, narrow: bool, cx: &Context<Self>) -> gpui::Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let id = entry.id;
        let info = entry.event.describe_in(lang);
        let expanded = self.expanded == Some(id);
        let color = match info.level {
            Level::Info => ui.lilac,
            Level::Warning => ui.warn,
            Level::Error => ui.danger,
        };
        let line = row()
            .gap(px(12.))
            .when(!narrow, |el| {
                el.child(ui.caption(format!("#{id}")).w(px(68.)).truncate())
            })
            .child(
                ui.caption(format!("+{}", elapsed(entry.elapsed_ms)))
                    .w(px(112.)),
            )
            .child(
                ui.caption(label(info.level, lang))
                    .w(px(if narrow { 56. } else { 68. }))
                    .flex_none()
                    .text_color(rgb(color)),
            )
            .when(!narrow, |el| {
                el.child(ui.text(info.message).min_w_0().flex_1().truncate())
            })
            .when(narrow, |el| el.child(div().flex_1()))
            .child(
                ui.icon_button(
                    format!("event-{id}"),
                    if expanded {
                        lang.text("收起", "Collapse")
                    } else {
                        lang.text("详情", "Details")
                    },
                    ui.caption(if expanded { "⌄" } else { "›" })
                        .text_size(px(18.)),
                )
                .aria_expanded(expanded)
                .on_click(cx.listener(move |this, _, _, cx| this.expand(id, cx))),
            );
        column()
            .w_full()
            .px(px(12.))
            .py(px(5.))
            .border_b_1()
            .border_color(rgb(ui.line))
            .hover(|el| el.bg(rgb(ui.row_hover)))
            .when(expanded, |el| el.bg(rgb(ui.raised)))
            .child(line)
            .when(narrow, |el| el.child(ui.text(info.message)))
            .when(expanded, |el| {
                el.child(
                    row()
                        .gap(px(12.))
                        .pl(px(if narrow { 0. } else { 92. }))
                        .when(narrow, |el| el.flex_col())
                        .pb(px(8.))
                        .child(ui.caption(info.detail).flex_1().min_w_0())
                        .child(
                            ui.button(
                                format!("inspect-{id}"),
                                lang.text("事件信息 · Ctrl+Enter", "Event info · Ctrl+Enter"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(entry))),
                        ),
                )
            })
    }

    fn footer(&self, narrow: bool, cx: &mut Context<Self>) -> gpui::Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let count = self.rows.visible.len();
        let dropped = self.rows.dropped();
        let merged = self.coalesced;
        let summary = if self.lost_anchor {
            crate::localized!(
                lang,
                "原记录已移除，已定位到最早保留项  ·  {count} 条",
                "Earlier events expired. Showing the oldest available · {count}"
            )
        } else if dropped > 0 {
            crate::localized!(
                lang,
                "{count} 条匹配  ·  已移除最早的 {dropped} 条",
                "{count} matches · {dropped} older events expired"
            )
        } else {
            crate::localized!(
                lang,
                "{count} 条匹配  ·  时间从宿主启动算起",
                "{count} matches · Time since host startup"
            )
        };
        row()
            .gap(px(10.))
            .child(ui.caption(summary).min_w_0().flex_1().truncate())
            .when(merged > 0 && !narrow, |el| {
                el.child(ui.caption(crate::localized!(
                    lang,
                    "已合并 {merged} 份快照",
                    "{merged} snapshots coalesced"
                )))
            })
            .child(
                ui.button(
                    "copy-log",
                    lang.text("复制结果", "Copy results"),
                    if count > 0 {
                        ButtonStyle::Quiet
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .when(count > 0, |el| {
                    el.on_click(cx.listener(|this, _, _, cx| this.copy(cx)))
                }),
            )
            .child(
                ui.button(
                    "save-log",
                    if self.export.is_some() {
                        lang.text("导出中…", "Exporting…")
                    } else {
                        lang.text("导出文本", "Export text")
                    },
                    if count > 0 && self.export.is_none() {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Disabled
                    },
                )
                .when(count > 0 && self.export.is_none(), |el| {
                    el.on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                }),
            )
    }
}

impl Render for Diagnostics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let narrow = f32::from(window.viewport_size().width) < 1000.;
        let short = f32::from(window.viewport_size().height) < 520.;
        let content = if self.rows.visible.is_empty() {
            row()
                .flex_1()
                .justify_center()
                .child(ui.caption(lang.text("没有符合条件的事件", "No matching events")))
        } else {
            div().flex_1().min_h_0().overflow_hidden().child(
                list(
                    self.list.clone(),
                    cx.processor(move |this, index: usize, _, cx| {
                        #[cfg(all(windows, feature = "smoke"))]
                        if let Some(built) = &mut this.built {
                            built.push(index);
                        }
                        this.item(this.rows.visible[index], narrow, cx)
                            .into_any_element()
                    }),
                )
                .size_full(),
            )
        };
        column()
            .min_h_0()
            .flex_1()
            .gap(px(if short { 3. } else { 12. }))
            .child(self.tools(narrow, short, cx))
            .child(content)
            .child(self.footer(narrow, cx))
    }
}
