//! Trusted controls stay outside the scrollable guest subtree.
use super::*;
use synra_host::ViewSession;

impl Workspace {
    fn toolbar_button(
        &self,
        id: &'static str,
        label: &'static str,
        icon: art::Icon,
        ui: &Palette,
    ) -> synra_ui::Button {
        if self.layout.compact {
            ui.icon_button(id, label, div().child(icon.draw(20., ui.ink)))
                .size(px(44.))
                .flex_none()
        } else {
            ui.button(id, label, ButtonStyle::Quiet)
        }
    }

    pub(super) fn surface(
        &self,
        card: &PluginCard,
        session: &ViewSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let back = session.view().and_then(|view| view.navigation(true));
        let action = session.view().and_then(|view| view.navigation(false));
        let weak = cx.weak_entity();
        let Some(guest_window) = &self.guest else {
            return column();
        };
        let scroll = guest_window.scroll(back.map(|(id, ..)| id));
        let guest = crate::renderer::content(
            lang,
            ui,
            crate::renderer::Surface {
                session,
                editors: &self.plugins.editors,
                scroll: &scroll,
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
            .gap(px(if self.layout.short { 4. } else { 12. }))
            .child(
                row()
                    .gap(px(if self.layout.compact { 4. } else { 10. }))
                    .flex_none()
                    .when_some(
                        back.and_then(|(id, _, _, _)| session.activation(id)),
                        |line, event| {
                            line.child(
                                self.toolbar_button(
                                    "plugin-back",
                                    lang.text("返回", "Back"),
                                    art::Icon::Back,
                                    ui,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| this.activate_surface(&event, cx),
                                )),
                            )
                        },
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                title(
                                    ui,
                                    back.map_or_else(
                                        || card.title.clone(),
                                        |(_, title, _, _)| title.to_owned(),
                                    ),
                                )
                                .truncate(),
                            )
                            .when(!self.layout.compact, |el| {
                                el.child(ui.caption(card.key.id.to_string()).truncate())
                            }),
                    )
                    .when_some(action, |line, (id, label, _, _)| {
                        let button = ui
                            .button("toolbar-action", label.to_owned(), ButtonStyle::Quiet)
                            .min_w_0()
                            .max_w(px((self.layout.width * 0.38).clamp(90., 240.)));
                        line.child(button.when_some(session.activation(id), |button, event| {
                            button.on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.activate_surface(&event, cx)
                                }),
                            )
                        }))
                    })
                    .when(!self.plugins.busy(), |el| {
                        let label = lang.text("刷新", "Refresh");
                        let refresh =
                            self.toolbar_button("refresh-view", label, art::Icon::Refresh, ui);
                        el.child(refresh.on_click(cx.listener(|this, _, window, cx| {
                            this.focus_page(window, cx);
                            this.refresh_surface(cx);
                        })))
                    })
                    .child(
                        self.toolbar_button(
                            "close-view",
                            lang.text("关闭", "Close"),
                            art::Icon::Close,
                            ui,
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
                    .track_scroll(&scroll)
                    .overflow_y_scroll()
                    .rounded(px(12.))
                    .bg(rgb(ui.screen))
                    .p(px(if self.layout.compact { 10. } else { 24. }))
                    .child(guest),
            )
    }
}
