use super::*;
use synra_ui::overlay::{cycle_focus, modal_layer};

impl DevicePage {
    pub(super) fn review(&mut self, id: Option<DeviceId>, w: &mut Window, cx: &mut Context<Self>) {
        if self.scan.is_some() || self.demo.review.is_some() {
            return;
        }
        if let Some(target) = self.demo.review_for(id) {
            self.demo.review = Some(target);
            self.cancel.focus(w, cx);
            cx.notify();
        }
    }

    pub(super) fn decide(&mut self, apply: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        if apply {
            let message = self.demo.confirm().map_or_else(
                || "记录已变化，请重新核对".to_string(),
                |count| format!("已移除 {count} 条曾见记录"),
            );
            self.show_selection();
            self.message(message, cx);
        } else {
            self.demo.review = None;
            cx.notify();
        }
    }

    pub(super) fn dialog(&self, review: &Review, width: f32, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let (title, subject, description, action) = match review {
            Review::All(rows) => (
                "清空所有曾见记录？",
                format!("共 {} 条曾见记录", rows.len()),
                "将清空本机的所有曾见记录，包括未显示在当前列表中的记录。已配对、附近和已屏蔽的设备不受影响。",
                "确认清空",
            ),
            Review::One(_, name) => (
                "移除曾见记录？",
                name.clone(),
                "仅移除此条记录。再次发现这台设备时，它会重新出现在列表中。",
                "确认移除",
            ),
        };
        let cancel = ui
            .button("cancel-review", "取消", Selected)
            .track_focus(&self.cancel)
            .h(px(44.))
            .on_click(cx.listener(|this, _, w, cx| this.decide(false, w, cx)));
        let confirm = ui
            .button("confirm-review", action, Quiet)
            .track_focus(&self.apply)
            .h(px(44.))
            .text_color(rgb(ui.danger))
            .on_click(cx.listener(|this, _, w, cx| this.decide(true, w, cx)));
        let modal = ui
            .panel()
            .id("device-review")
            .role(Role::AlertDialog)
            .aria_label(title)
            .aria_description(format!("{subject}。{description}"))
            .w(px((width - 32.).clamp(240., 436.)))
            .p(px(20.))
            .gap(px(15.))
            .shadow_lg()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => this.decide(false, w, cx),
                    "tab" => cycle_focus(
                        &[&this.cancel, &this.apply],
                        ev.keystroke.modifiers.shift,
                        w,
                        cx,
                    ),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(ui.section_heading(title))
            .child(ui.text(subject))
            .child(ui.caption(description))
            .child(
                row()
                    .gap(px(10.))
                    .justify_end()
                    .child(cancel)
                    .child(confirm),
            );
        modal_layer(modal)
    }
}
