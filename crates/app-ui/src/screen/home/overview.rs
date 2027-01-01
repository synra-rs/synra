use super::*;
use crate::model::home::Guide;

impl Workspace {
    pub(super) fn overview(&self, snapshot: &Snapshot, short: bool, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let step = !matches!(self.home_model.guide, Guide::Ready | Guide::Waiting);
        let mut page = column().flex_none().gap(px(16.));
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
            .child(ui.note("device-summary", summary).flex_1().min_w_0())
            .child(
                ui.button(
                    "manage-devices",
                    lang.text("管理设备", "Manage devices"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Page::Devices, w, cx))),
            );
        if shortcuts {
            page = page.child(self.favorites(&snapshot.plugins, short, cx));
        }
        let pending = snapshot
            .transfers
            .iter()
            .filter(|task| task.deferred && task.status.awaiting());
        let count = pending.clone().count();
        if count > 0 {
            page = page
                .child(ui.section_heading(crate::localized!(
                    lang,
                    "待处理请求 · {count}",
                    "Pending requests · {count}"
                )))
                .children(pending.map(|task| self.transfer_card(task, false, cx)));
        }
        let mut context = column().flex_none().gap(px(6.));
        if step {
            context = context.child(self.guidance(snapshot, shortcuts || count > 0, cx));
        }
        if shortcuts || count > 0 {
            context = context.px_3().py_2().rounded(px(14.)).bg(rgb(ui.surface));
            if step {
                context = context.child(ui.divider());
            }
        }
        column().flex_1().min_h_0().child(
            column()
                .id("overview-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(page.child(context.child(stats))),
        )
    }
}
