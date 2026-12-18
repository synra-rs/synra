//! Development fixture only. No guest runtime or system effects.
use crate::{renderer, workspace::Workspace};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};
use synra_host::view::{Component, Node, Tree};
use synra_host::{Activation, ViewSession};
use synra_ui::{ButtonStyle, column, palette::*, row};

pub struct Preview {
    session: ViewSession,
    count: u64,
}

impl Preview {
    #[cfg(feature = "smoke")]
    pub fn state(&self) -> (bool, u64) {
        (self.session.view().is_some(), self.count)
    }

    pub fn new() -> Self {
        let mut preview = Self {
            session: ViewSession::default(),
            count: 0,
        };
        preview.publish();
        preview
    }

    fn publish(&mut self) {
        let ticket = self.session.begin_read();
        let nodes = vec![
            Node {
                id: 0,
                component: Component::Column(Box::new([1, 2, 3])),
            },
            Node {
                id: 1,
                component: Component::Text("点击按钮，查看组件状态如何更新。".into()),
            },
            Node {
                id: 2,
                component: Component::Status(format!("已点击 {} 次", self.count).into()),
            },
            Node {
                id: 3,
                component: Component::Button {
                    label: "增加一次".into(),
                    enabled: true,
                    binding: "increment".into(),
                },
            },
        ];
        let view = Tree { root: 0, nodes }.validate(&["increment"]);
        self.session
            .publish(ticket, view)
            .expect("valid built-in preview");
    }

    fn activate(&mut self, event: &Activation) {
        if self.session.take_activation(event) == Some("increment") {
            self.count = self.count.saturating_add(1);
            self.publish();
        }
    }

    pub fn render(&self, cx: &mut Context<Workspace>) -> Div {
        let ui = current(cx);
        let weak = cx.weak_entity();
        let active = self.session.view().is_some();
        let panel = renderer::content(
            ui,
            &self.session,
            &renderer::Editors::default(),
            move |event, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(preview) = &mut this.preview {
                        preview.activate(&event);
                        cx.notify();
                    }
                });
            },
        );
        row()
            .justify_center()
            .flex_1()
            .rounded(px(16.))
            .bg(rgb(ui.surface))
            .child(
                column()
                    .w(px(492.))
                    .gap(px(18.))
                    .child(
                        row()
                            .justify_between()
                            .child(
                                ui.text("计数器")
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                ui.button(
                                    "revoke",
                                    if active {
                                        "撤销会话"
                                    } else {
                                        "重新打开"
                                    },
                                    ButtonStyle::Selected,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Some(example) = &mut this.preview {
                                            if example.session.view().is_some() {
                                                example.session.revoke();
                                            } else {
                                                *example = Preview::new();
                                            }
                                            cx.notify();
                                        }
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("preview-surface")
                            .overflow_y_scroll()
                            .h(px(205.))
                            .p(px(24.))
                            .bg(rgb(ui.screen))
                            .border_1()
                            .border_color(rgb(ui.line))
                            .rounded(px(12.))
                            .when(active, |el| el.child(panel))
                            .when(!active, |el| {
                                el.child(ui.caption("会话已撤销，原控件已失效。"))
                            }),
                    )
                    .child(ui.caption("本地组件示例 · 未加载 Wasm 插件")),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_click_and_old_session_are_ignored() {
        let mut example = Preview::new();
        let click = example.session.activation(3).unwrap();
        example.activate(&click);
        example.activate(&click);
        assert_eq!(example.count, 1);
        let old = example.session.activation(3).unwrap();
        example.session.revoke();
        example.activate(&old);
        assert_eq!(example.count, 1);
        let mut next = Preview::new();
        next.activate(&old);
        assert_eq!(next.count, 0);
    }
}
