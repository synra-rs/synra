use super::*;

impl Workspace {
    // The request is separate from the scroll layout. Never cover a pending decision.
    pub(crate) fn request_layer(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.activity_open.get()
            || self.palette.is_some()
            || self.live.confirm.is_some()
            || self.live.incoming.is_some()
            || self.settings.event.is_some()
            || self.plugins.file.is_some()
            || self.plugins.confirm.is_some()
            || self.plugins.choosing.is_some()
            || self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.review.is_some())
        {
            return None;
        }
        let banner = if self.guest.is_some() {
            self.external_banner(cx)
        } else {
            self.open_banner(cx).or_else(|| self.external_banner(cx))
        }?;
        let ui = current(cx);
        let height = (self.layout.height - 130.).clamp(64., 270.);
        Some(
            div()
                .absolute()
                .bottom(px(if self.layout.height < 330. && self.guest.is_none() {
                    4.
                } else {
                    54.
                }))
                .left(px(12.))
                .right(px(12.))
                .flex()
                .justify_center()
                .child(
                    column()
                        .id("external-request")
                        .max_h(px(height))
                        .overflow_y_scroll()
                        .w_full()
                        .max_w(px(640.))
                        .px(px(12.))
                        .py(px(4.))
                        .rounded(px(12.))
                        .shadow_lg()
                        .border_1()
                        .border_color(rgb(ui.line))
                        .bg(rgb(ui.surface))
                        .occlude()
                        .child(banner),
                ),
        )
    }
}
