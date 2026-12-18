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
                let name = level.map_or("全部", label);
                ui.button(
                    format!("log-{name}"),
                    name,
                    choice(self.rows.level == level),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.refilter(level, cx)))
            }))
            .child(div().w(px(1.)).h(px(20.)).bg(rgb(ui.line)))
            .child(
                ui.button(
                    "pause-log",
                    if self.paused { "继续" } else { "暂停" },
                    choice(self.paused),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_pause(cx))),
            )
            .child(
                ui.button("follow-log", "跟随最新", choice(self.following))
                    .on_click(cx.listener(|this, _, _, cx| this.follow(cx))),
            )
    }

    fn item(&self, entry: Entry, cx: &Context<Self>) -> gpui::Div {
        let ui = current(cx);
        let id = entry.id;
        let info = entry.event.describe();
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
                ui.caption(label(info.level))
                    .w(px(40.))
                    .text_color(rgb(color)),
            )
            .child(ui.text(info.message).min_w_0().flex_1().truncate())
            .child(
                ui.button(
                    format!("event-{id}"),
                    if expanded { "收起" } else { "详情" },
                    choice(expanded),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.expand(id, cx))),
            );
        column()
            .w_full()
            .px(px(12.))
            .py(px(5.))
            .border_b_1()
            .border_color(rgb(ui.line))
            .when(expanded, |el| el.bg(rgb(ui.raised)))
            .child(line)
            .when(expanded, |el| {
                el.child(ui.caption(info.detail).pl(px(256.)).pb(px(10.)))
            })
    }

    fn footer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let ui = current(cx);
        let count = self.rows.visible.len();
        let dropped = self.rows.dropped();
        let summary = if self.lost_anchor {
            format!("原记录已移除，已定位到最早保留项  ·  {count} 条")
        } else if dropped > 0 {
            format!("{count} 条匹配  ·  已移除最早的 {dropped} 条")
        } else {
            format!("{count} 条匹配  ·  时间从宿主启动算起")
        };
        row()
            .gap(px(10.))
            .child(ui.caption(summary).min_w_0().flex_1().truncate())
            .when_some(self.feedback, |el, message| {
                el.child(ui.status(message, Tone::Neutral))
            })
            .child(
                ui.button(
                    "copy-log",
                    "复制结果",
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
                        "导出中…"
                    } else {
                        "导出文本"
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
        let ui = current(cx);
        let content = if self.rows.visible.is_empty() {
            row()
                .flex_1()
                .justify_center()
                .child(ui.caption("没有符合条件的事件"))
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
