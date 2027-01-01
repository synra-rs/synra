use super::{panel, title, trust};
use crate::{art, workspace::Workspace};
use gpui::{ClipboardItem, Context, Div, div, prelude::*, px, rgb};
use synra_ui::{ButtonStyle, palette::*, row};

impl Workspace {
    pub(super) fn detail(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let detail = panel(ui)
            .when_else(
                self.layout.compact,
                |el| el.flex_1().min_w_0(),
                |el| el.w(px(332.)).flex_none(),
            )
            .p(px(if self.layout.compact { 16. } else { 22. }))
            .gap(px(14.));
        let Some(card) = self.devices.current() else {
            return detail.items_center().justify_center().child(
                ui.caption(lang.text("选择设备查看详情", "Select a device to see details")),
            );
        };
        let (label, tone) = trust(card, lang);
        let id = card.device_id;
        let copied = self.copied == Some(id);
        let content = detail
            .id("device-details")
            .overflow_y_scroll()
            .child(row().justify_center().mt(px(14.)).child(art::hardware(
                ui,
                &card.platform,
                true,
            )))
            .child(
                title(ui, card.display_name.clone())
                    .text_center()
                    .truncate(),
            )
            .child(
                row()
                    .gap_2()
                    .justify_center()
                    .child(ui.caption(card.platform.clone()).truncate())
                    .child(ui.status(label, tone)),
            )
            .child(div().h(px(1.)).bg(rgb(ui.line)).my(px(5.)))
            .child(
                row()
                    .justify_between()
                    .child(ui.caption(lang.text("连接状态", "Status")))
                    .child(ui.text(match &self.live.snapshot {
                        None => lang.text("未检测", "Unknown"),
                        Some(_) if card.blocked => lang.text("已屏蔽", "Blocked"),
                        Some(_) if card.online => lang.text("已连接", "Connected"),
                        Some(s) if s.nearby.contains(&id) => lang.text("附近可见", "Nearby"),
                        Some(_) => lang.text("未发现", "Not found"),
                    })),
            )
            .child(ui.divider())
            .child(ui.caption(lang.text("设备 ID", "Device ID")))
            .child(ui.caption(id.to_string()))
            .child(div().flex_1())
            .child(
                synra_ui::action_bar()
                    .flex_wrap()
                    .when_some(self.device_action(card, cx), |el, action| el.child(action))
                    .child(
                        ui.button(
                            "copy-id",
                            if copied {
                                lang.text("已复制", "Copied")
                            } else {
                                lang.text("复制 ID", "Copy ID")
                            },
                            ButtonStyle::Quiet,
                        )
                        .min_w(px(86.))
                        .track_focus(&self.copy_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.devices.is_selected(id) {
                                cx.write_to_clipboard(ClipboardItem::new_string(id.to_string()));
                                this.copied = Some(id);
                                cx.notify();
                            }
                        })),
                    ),
            );
        gpui::div()
            .flex()
            .min_h_0()
            .when_else(
                self.layout.compact,
                |el| el.flex_1().min_w_0(),
                |el| el.flex_none(),
            )
            .child(content)
    }
}
