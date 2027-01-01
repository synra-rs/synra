use crate::{
    IMPLEMENTATION,
    gallery::Gallery,
    scenario::{Case, Command},
};
use gpui::{prelude::*, *};
use synra_ui::{
    ButtonStyle::*,
    Tone, column,
    palette::{Appearance, current},
    row,
};

impl Gallery {
    pub fn tool(&self, label: &'static str, cmd: Command, cx: &Context<Self>) -> AnyElement {
        current(cx)
            .button(SharedString::from(format!("tool-{cmd:?}")), label, Quiet)
            .on_click(cx.listener(move |v, _, w, cx| v.execute(cmd, w, cx)))
            .into_any_element()
    }

    fn inspector(&self, cx: &Context<Self>) -> Div {
        use Command::*;
        let mut controls = column()
            .w(px(165.))
            .flex_none()
            .gap_1()
            .child(current(cx).caption(self.tr("模拟响应", "Simulation")));
        let choices = match self.state.case {
            Case::Button => vec![
                ("成功", "Success", Succeed),
                ("失败", "Failure", Fail),
                ("超时", "Timeout", Timeout),
                ("旧回复", "Late reply", Late),
            ],
            Case::Select | Case::Mixed => vec![
                ("重排", "Reorder", Reorder),
                ("B 离线", "B offline", Offline),
                ("配对到达", "Incoming", Pair),
            ],
            Case::Dialog => vec![("配对到达", "Incoming", Pair)],
            Case::Input => vec![("旧快照", "Old snapshot", Snapshot)],
        };
        for (zh, en, cmd) in choices {
            controls = controls.child(self.tool(self.tr(zh, en), cmd, cx));
        }
        controls.child(self.tool(self.tr("撤权", "Revoke"), Revoke, cx))
    }

    fn panel(&self, cx: &Context<Self>) -> Div {
        let s = &self.state;
        let p = current(cx);
        let title = match s.case {
            Case::Button => self.tr("登记程序", "Register application"),
            Case::Select => self.tr("选择目标", "Select a target"),
            Case::Dialog => self.tr("弹窗焦点", "Dialog focus"),
            Case::Input => self.tr("设备名称", "Device name"),
            Case::Mixed => self.tr("插件操作", "Plugin action"),
        };
        let content = column()
            .flex_1()
            .min_w_0()
            .bg(rgb(p.surface))
            .rounded_lg()
            .p_4()
            .gap_2()
            .child(p.caption(s.case.label()))
            .child(p.text(title))
            .when(
                matches!(s.case, Case::Input | Case::Dialog | Case::Mixed),
                |v| v.child(self.input(cx)),
            )
            .when(matches!(s.case, Case::Select | Case::Mixed), |v| {
                v.child(self.chooser(cx))
            })
            .when(!s.order.contains(&'B'), |v| {
                v.child(p.caption(self.tr("B 已离线，请重新选择", "B offline · select again")))
            })
            .when(s.revoked, |v| {
                v.child(p.status(self.tr("已撤权", "Revoked"), Tone::Warning))
            });
        let (label, cmd) = match s.case {
            Case::Button => (self.tr("登记", "Register"), Command::Register),
            Case::Mixed => (self.tr("发送", "Send"), Command::Send),
            Case::Input => (self.tr("保存", "Save"), Command::Save),
            _ => return content,
        };
        content
            .child(
                row()
                    .items_start()
                    .debug_selector(|| "submit-hit".to_string())
                    .child(self.action("submit", label, cmd, &self.submit, cx)),
            )
            .when(s.failed, |v| {
                v.child(p.status(self.tr("失败，可重试", "Failed · retry"), Tone::Warning))
            })
    }

    pub fn reset(&mut self, case: Case, w: &mut Window, cx: &mut Context<Self>) {
        let mut next = Self::for_case(case, w, cx);
        next.english = self.english;
        *self = next;
        cx.notify();
    }
}

impl Render for Gallery {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = current(cx);
        let s = &self.state;
        let narrow = w.viewport_size().width < px(780.);
        let mut cases = column().gap_1().w(px(104.)).flex_none();
        for case in Case::ALL {
            cases = cases.child(
                p.button(
                    case.label(),
                    case.label(),
                    if case == s.case { Selected } else { Quiet },
                )
                .on_click(cx.listener(move |v, _, w, cx| v.reset(case, w, cx))),
            );
        }
        let controls = row()
            .gap_2()
            .justify_between()
            .child(p.text(IMPLEMENTATION))
            .child(
                row()
                    .gap_1()
                    .when(narrow, |r| {
                        r.child(p.button("tools", self.tr("调节", "Tools"), Quiet).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.show_tools = !v.show_tools;
                                cx.notify()
                            }),
                        ))
                    })
                    .child(
                        p.button("theme", self.tr("切换主题", "Theme"), Quiet)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let dark =
                                    cx.try_global::<Appearance>().copied().unwrap_or_default()
                                        == Appearance::Dark;
                                cx.set_global(if dark {
                                    Appearance::Light
                                } else {
                                    Appearance::Dark
                                });
                                cx.refresh_windows();
                            })),
                    )
                    .child(
                        p.button("language", self.tr("English", "中文"), Quiet)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.english = !v.english;
                                cx.notify()
                            })),
                    )
                    .child(
                        p.button("reset", self.tr("重置", "Reset"), Selected)
                            .on_click(cx.listener(|v, _, w, cx| v.reset(v.state.case, w, cx))),
                    ),
            );
        let mut journal = column().flex_none().gap_1().child(p.text(format!(
            "{} · {} {}   /   {} {}   /   {} {}",
            self.focus_name(w, cx),
            s.callbacks,
            self.tr("回调", "callbacks"),
            s.requests.len(),
            self.tr("请求", "requests"),
            s.approvals,
            self.tr("批准", "approvals")
        )));
        for event in s.events.iter().take(if narrow { 2 } else { 4 }) {
            journal = journal.child(p.caption(event.clone()));
        }
        column()
            .id("gallery")
            .relative()
            .size_full()
            .bg(rgb(p.screen))
            .text_color(rgb(p.ink))
            .text_size(px(14.))
            .capture_key_down(cx.listener(Self::key))
            .capture_key_up(cx.listener(|v, event: &KeyUpEvent, w, cx| {
                if matches!(
                    event.keystroke.key.as_str(),
                    "enter" | "escape" | "space" | "tab"
                ) {
                    v.state
                        .record(format!("{} ↑ {}", v.focus_name(w, cx), event.keystroke.key));
                    cx.notify();
                }
            }))
            .child(
                column()
                    .size_full()
                    .gap_3()
                    .p_4()
                    .child(controls)
                    .child(
                        row()
                            .items_start()
                            .gap_3()
                            .min_h_0()
                            .flex_1()
                            .child(cases)
                            .child(
                                column()
                                    .id("viewport")
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .overflow_y_scroll()
                                    .child(self.panel(cx)),
                            )
                            .when(!narrow || self.show_tools, |r| r.child(self.inspector(cx))),
                    )
                    .child(journal),
            )
            .when_some(s.modal, |el, kind| el.child(self.dialog(kind, cx)))
    }
}
