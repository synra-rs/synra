//! Trusted controls stay outside the scrollable guest subtree.
use super::*;
use synra_host::ViewSession;

impl Workspace {
    pub(super) fn surface(
        &self,
        card: &PluginCard,
        session: &ViewSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let weak = cx.weak_entity();
        let Some(guest_window) = &self.guest else {
            return column();
        };
        let guest = crate::renderer::content(
            lang,
            ui,
            crate::renderer::Surface {
                session,
                editors: &self.plugins.editors,
                scroll: &guest_window.scroll,
            },
            window,
            cx,
            move |event, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.plugins.editors.composing(window, cx) {
                        return;
                    }
                    this.activate_surface(&event, cx);
                });
            },
        );
        #[cfg(feature = "smoke")]
        let guest = if session.view().is_some() && self.plugins.error.is_none() {
            guest_window.timeline().observe(guest)
        } else {
            guest
        };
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
                            .child(title(ui, card.title.clone()).truncate())
                            .child(ui.caption(card.key.id.to_string()).truncate()),
                    )
                    .when(!self.plugins.busy(), |el| {
                        el.child(
                            ui.button(
                                "refresh-view",
                                lang.text("刷新", "Refresh"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.focus_page(window, cx);
                                    this.refresh_surface(cx);
                                },
                            )),
                        )
                    })
                    .child(
                        ui.button(
                            "close-view",
                            lang.text("关闭", "Close"),
                            ButtonStyle::Selected,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_guest(window, cx);
                        })),
                    ),
            )
            .child(
                column()
                    .id(format!("surface-{}-{}", card.key.id, card.key.revision))
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&guest_window.scroll)
                    .overflow_y_scroll()
                    .rounded(px(12.))
                    .bg(rgb(ui.screen))
                    .p(px(24.))
                    .child(guest),
            )
    }
}
