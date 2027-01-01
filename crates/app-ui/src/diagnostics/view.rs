use gpui::{Context, Window, div, list, prelude::*, px, rgb};
use synra_host::diagnostics::{Entry, Level};
use synra_ui::{ButtonStyle, Tone, column, palette::*, row};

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
    fn tools(&self, cx: &mut Context<Self>) -> gpui::Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let levels = [
            None,
            Some(Level::Info),
            Some(Level::Warning),
            Some(Level::Error),
        ];
        row()
            .gap(px(6.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .mr(px(8.))
                    .child(self.search.clone()),
            )
            .children(levels.map(|level| {
                let name = level.map_or(lang.text("全部", "All"), |level| label(level, lang));
                ui.button(
                    format!("log-{level:?}"),
                    name,
                    choice(self.rows.level == level),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.refilter(level, cx)))
            }))
            .child(div().w(px(1.)).h(px(20.)).bg(rgb(ui.line)))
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
                .on_click(cx.listener(|this, _, _, cx| this.toggle_pause(cx))),
            )
            .child(
                ui.button(
                    "follow-log",
                    lang.text("跟随最新", "Follow latest"),
                    choice(self.following),
                )
                .on_click(cx.listener(|this, _, _, cx| this.follow(cx))),
            )
    }

    fn item(&self, entry: Entry, cx: &Context<Self>) -> gpui::Div {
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
            .child(ui.caption(format!("#{id}")).w(px(68.)).truncate())
            .child(
                ui.caption(format!("+{}", elapsed(entry.elapsed_ms)))
                    .w(px(112.)),
            )
            .child(
                ui.caption(label(info.level, lang))
                    .w(px(68.))
                    .flex_none()
                    .text_color(rgb(color)),
            )
            .child(ui.text(info.message).min_w_0().flex_1().truncate())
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
            .when(expanded, |el| {
                el.child(
                    row()
                        .gap(px(12.))
                        .pl(px(92.))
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

    fn footer(&self, cx: &mut Context<Self>) -> gpui::Div {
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
            .when(merged > 0, |el| {
                el.child(ui.caption(crate::localized!(
                    lang,
                    "已合并 {merged} 份快照",
                    "{merged} snapshots coalesced"
                )))
            })
            .when_some(self.feedback, |el, message| {
                el.child(ui.status(message, Tone::Neutral))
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let content = if self.rows.visible.is_empty() {
            row()
                .flex_1()
                .justify_center()
                .child(ui.caption(lang.text("没有符合条件的事件", "No matching events")))
        } else {
            div().flex_1().min_h_0().overflow_hidden().child(
                list(
                    self.list.clone(),
                    cx.processor(|this, index: usize, _, cx| {
                        #[cfg(all(windows, feature = "smoke"))]
                        if let Some(built) = &mut this.built {
                            built.push(index);
                        }
                        this.item(this.rows.visible[index], cx).into_any_element()
                    }),
                )
                .size_full(),
            )
        };
        column()
            .min_h_0()
            .flex_1()
            .gap(px(12.))
            .child(self.tools(cx))
            .child(content)
            .child(self.footer(cx))
    }
}
