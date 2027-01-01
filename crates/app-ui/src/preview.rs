//! Development fixture only. No guest runtime or system effects.
use crate::{renderer, workspace::Workspace};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};
use synra_host::view::{Component, Node, Tree};
use synra_host::{Activation, ViewSession};
use synra_ui::{ButtonStyle, column, palette::*, row};

pub struct Preview {
    session: ViewSession,
    scroll: gpui::ScrollHandle,
    count: u64,
    language: synra_host::Language,
}

impl Preview {
    #[cfg(feature = "smoke")]
    pub fn state(&self) -> (bool, u64) {
        (self.session.view().is_some(), self.count)
    }

    pub fn new(language: synra_host::Language) -> Self {
        let mut preview = Self {
            session: ViewSession::default(),
            scroll: gpui::ScrollHandle::new(),
            count: 0,
            language,
        };
        preview.publish();
        preview
    }

    fn publish(&mut self) {
        let lang = self.language;
        let ticket = self.session.begin_read();
        let nodes = vec![
            Node {
                id: 0,
                component: Component::Column(Box::new([1, 2, 3])),
            },
            Node {
                id: 1,
                component: Component::Text(
                    lang.text(
                        "点击按钮，查看组件状态如何更新。",
                        "Press the button to see the component update.",
                    )
                    .into(),
                ),
            },
            Node {
                id: 2,
                component: Component::Status(
                    crate::localized!(lang, "已点击 {} 次", "Clicks · {}", self.count).into(),
                ),
            },
            Node {
                id: 3,
                component: Component::Button {
                    label: lang.text("增加一次", "Increment").into(),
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

    pub fn render(&self, window: &mut gpui::Window, cx: &mut Context<Workspace>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let weak = cx.weak_entity();
        let active = self.session.view().is_some();
        let panel = renderer::content(
            lang,
            ui,
            renderer::Surface {
                session: &self.session,
                editors: &renderer::Editors::default(),
                scroll: &self.scroll,
            },
            window,
            cx,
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
                                ui.text(lang.text("计数器", "Counter"))
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                ui.button(
                                    "revoke",
                                    if active {
                                        lang.text("撤销会话", "Revoke session")
                                    } else {
                                        lang.text("重新打开", "Reopen")
                                    },
                                    ButtonStyle::Selected,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(example) = &mut this.preview {
                                            if example.session.view().is_some() {
                                                example.session.revoke();
                                            } else {
                                                *example = Preview::new(lang);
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
                            .track_scroll(&self.scroll)
                            .overflow_y_scroll()
                            .h(px(205.))
                            .p(px(24.))
                            .bg(rgb(ui.screen))
                            .border_1()
                            .border_color(rgb(ui.line))
                            .rounded(px(12.))
                            .when(active, |el| el.child(panel))
                            .when(!active, |el| {
                                el.child(ui.caption(lang.text(
                                    "会话已撤销，原控件已失效。",
                                    "Session revoked. The previous controls are inactive.",
                                )))
                            }),
                    )
                    .child(ui.caption(lang.text(
                        "本地组件示例 · 未加载 Wasm 插件",
                        "Local component demo · No Wasm plugin loaded",
                    ))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_click_and_old_session_are_ignored() {
        let mut example = Preview::new(Default::default());
        let click = example.session.activation(3).unwrap();
        example.activate(&click);
        example.activate(&click);
        assert_eq!(example.count, 1);
        let old = example.session.activation(3).unwrap();
        example.session.revoke();
        example.activate(&old);
        assert_eq!(example.count, 1);
        let mut next = Preview::new(Default::default());
        next.activate(&old);
        assert_eq!(next.count, 0);
    }
}
