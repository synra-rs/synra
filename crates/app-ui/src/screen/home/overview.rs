use super::*;
use crate::model::home::Guide;

impl Workspace {
    pub(super) fn overview(&self, snapshot: &Snapshot, short: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let step = !matches!(self.home_model.guide, Guide::Ready | Guide::Waiting);
        let mut page = column().flex_1().min_h_0().gap(px(18.));
        let shortcuts = self.home_model.favorite_count() > 0;
        let summary = if snapshot.devices_unavailable() {
            lang.text("暂时无法读取设备", "Devices unavailable")
                .to_owned()
        } else {
            crate::localized!(
                lang,
                "附近 {} 台  ·  已配对 {} 台",
                "{} nearby  ·  {} paired",
                snapshot.nearby.len(),
                snapshot.paired_count
            )
        };
        let stats = row()
            .flex_none()
            .gap(px(10.))
            .child(art::Icon::Devices.draw(20., ui.muted))
            .child(ui.caption(summary).flex_1().min_w_0().truncate())
            .child(
                ui.button(
                    "manage-devices",
                    lang.text("管理设备", "Manage devices"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Devices, w, cx))),
            );
        let mut deferred = snapshot
            .transfers
            .iter()
            .filter(|t| t.status.awaiting() && t.deferred)
            .peekable();
        if deferred.peek().is_some() {
            return page.child(
                column()
                    .id("home-pending")
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(12.))
                    .child(title(ui, lang.text("待处理请求", "Pending requests")))
                    .children(deferred.map(|task| self.transfer_card(task, false, cx)))
                    .child(stats)
                    .when(self.home_model.favorite_count() > 0, |el| {
                        el.child(self.favorites(&snapshot.plugins, short, cx))
                    }),
            );
        }
        page = page
            .when(step, |el| el.child(self.guidance(snapshot, shortcuts, cx)))
            .child(stats);
        if self.home_model.favorite_count() > 0 {
            page = page.child(self.favorites(&snapshot.plugins, short, cx));
        }
        if self.layout.compact {
            return column().flex_1().min_h_0().child(
                column()
                    .id("overview-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(page.flex_none()),
            );
        }
        page
    }
}
