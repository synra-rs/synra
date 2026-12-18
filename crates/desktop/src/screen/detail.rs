use super::{panel, title, trust};
use crate::{art, workspace::Workspace};
use gpui::{ClipboardItem, Context, Div, div, prelude::*, px, rgb};
use synra_ui::{ButtonStyle, column, palette::*, row};

impl Workspace {
    pub(super) fn detail(&self, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let detail = panel(ui).w(px(352.)).flex_none().p(px(22.)).gap(px(14.));
        if let Some(pairing) = self.live.snapshot.as_ref().and_then(|s| s.pairing.as_ref()) {
            return self.pairing_prompt(detail, pairing, cx);
        }
        if let Some(action) = self.live.confirm {
            return self.confirm_change(detail, action, cx);
        }
        let Some(card) = self.devices.current() else {
            return detail
                .items_center()
                .justify_center()
                .child(ui.caption("选择设备查看详情"));
        };
        let (label, tone) = trust(card);
        let id = card.device_id;
        let copied = self.copied == Some(id);
        detail
            .child(
                row()
                    .justify_between()
                    .child(ui.caption("设备详情"))
                    .child(ui.status(label, tone)),
            )
            .child(art::illustration(ui, &card.platform))
            .child(
                title(ui, card.display_name.clone())
                    .text_center()
                    .truncate(),
            )
            .child(ui.caption(card.platform.clone()).text_center().truncate())
            .child(div().h(px(1.)).bg(rgb(ui.line)).my(px(5.)))
            .child(
                row()
                    .justify_between()
                    .child(ui.caption("连接状态"))
                    .child(ui.text(match &self.live.snapshot {
                        None => "未检测",
                        Some(_) if card.blocked => "已屏蔽",
                        Some(_) if card.online => "已连接",
                        Some(s) if s.nearby.contains(&id) => "附近可见",
                        Some(_) => "未发现",
                    })),
            )
            .child(
                column()
                    .gap(px(5.))
                    .child(ui.caption("设备 ID"))
                    .child(ui.text(id.to_string()).text_size(px(13.))),
            )
            .child(div().flex_1())
            .when_some(self.device_action(card, cx), |el, action| el.child(action))
            .child(
                ui.button(
                    "copy-id",
                    if copied {
                        "已复制"
                    } else {
                        "复制设备 ID"
                    },
                    ButtonStyle::Selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.devices.is_selected(id) {
                        cx.write_to_clipboard(ClipboardItem::new_string(id.to_string()));
                        this.copied = Some(id);
                        cx.notify();
                    }
                })),
            )
    }
}
