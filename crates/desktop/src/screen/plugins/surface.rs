//! Trusted controls stay outside the scrollable guest subtree.
use super::*;
use synra_host::ViewSession;

impl Workspace {
    pub(super) fn surface(
        &self,
        card: &PluginCard,
        session: &ViewSession,
        cx: &mut Context<Self>,
    ) -> Div {
        let weak = cx.weak_entity();
        let guest =
            crate::renderer::content(session, &self.plugins.editors, move |event, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.plugins.editors.composing(window, cx) {
                        return;
                    }
                    this.focus_page(window, cx);
                    this.activate_surface(&event, cx);
                });
            });
        column()
            .flex_1()
            .min_h_0()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(title(card.title.clone()).truncate())
                            .child(caption(card.key.id.to_string()).truncate()),
                    )
                    .when(!self.plugins.busy(), |el| {
                        el.child(button("refresh-view", "刷新", ButtonStyle::Quiet).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.focus_page(window, cx);
                                this.refresh_surface(cx);
                            }),
                        ))
                    })
                    .child(
                        button("close-view", "返回详情", ButtonStyle::Selected).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.plugins.clear_draft();
                                this.plugins.error = None;
                                this.focus_page(window, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                column()
                    .id(format!("surface-{}-{}", card.key.id, card.key.revision))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .rounded(px(12.))
                    .bg(rgb(SCREEN))
                    .p(px(24.))
                    .child(guest),
            )
    }
}
