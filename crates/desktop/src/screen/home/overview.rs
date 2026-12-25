use super::*;
use crate::model::home::Guide;

impl Workspace {
    pub(super) fn overview(&self, snapshot: &Snapshot, short: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let step = !matches!(self.home_model.guide, Guide::Ready | Guide::Waiting);
        let mut page = column().flex_1().min_h_0().gap(px(18.));
        if let Some(error) = &self.error {
            page = page.child(ui.text(error.clone()).text_color(rgb(ui.danger)));
        }
        let heading = row()
            .gap(px(10.))
            .child(art::Icon::Devices.draw(22., ui.lilac))
            .child(
                ui.text(lang.text("设备概况", "Devices"))
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(div().flex_1())
            .child(
                ui.button(
                    "manage-devices",
                    lang.text("管理设备", "Manage devices"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Devices, w, cx))),
            );
        let stats = panel(ui).gap(px(12.)).p(px(20.)).child(heading).when_else(
            snapshot.devices_unavailable(),
            |it| it.child(ui.caption(lang.text("暂时无法读取设备", "Cannot load devices"))),
            |it| {
                it.child(
                    row()
                        .child(metric(
                            ui,
                            snapshot.nearby.len(),
                            lang.text("附近可见", "Nearby"),
                        ))
                        .child(metric(
                            ui,
                            snapshot.paired_count,
                            lang.text("已配对", "Paired"),
                        ))
                        .child(metric(
                            ui,
                            snapshot.plugins.installed.len(),
                            lang.text("已安装插件", "Installed plugins"),
                        )),
                )
            },
        );
        page = page.when(step, |el| el.child(self.guidance(snapshot, false, cx)));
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
        page = page.child(stats);
        if self.home_model.favorite_count() > 0 {
            page = page.child(self.favorites(&snapshot.plugins, short, cx));
        }
        page
    }
}
