use super::*;
use synra_ui::overlay::{cycle_focus, modal_layer};

impl DevicePage {
    pub(super) fn review(
        &mut self,
        target: Option<(DeviceId, Filter)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(review) = self.state.review_for(target.map(|(id, _)| id)) {
            if let (Some((_, expected)), Review::One(_, _, actual)) = (target, &review)
                && expected != *actual
            {
                return;
            }
            self.state.review = Some(review);
            self.cancel.focus(w, cx);
            cx.notify();
        }
    }

    pub(super) fn decide(&mut self, apply: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.state.review.take() else {
            return;
        };
        self.focus.focus(w, cx);
        if apply {
            self.dispatch(Command::Change(review), cx);
        }
        cx.notify();
    }

    pub(super) fn dialog(
        &self,
        review: &Review,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let (title, subject, description, action) = match review {
            Review::All(rows) => (
                "清空所有曾见记录？",
                format!("共 {} 条曾见记录", rows.count()),
                "将清空本机的所有曾见记录，包括未显示在当前列表中的记录。已配对、附近和已屏蔽的设备不受影响。",
                "确认清空",
            ),
            Review::One(_, name, Filter::Paired) => (
                "解除配对？",
                name.clone(),
                "本机将移除配对关系并中断与该设备的传输。重新配对前请在对方设备上也解除配对。",
                "解除配对",
            ),
            Review::One(_, name, Filter::Blocked) => (
                "解除屏蔽？",
                name.clone(),
                "对方可再次请求配对，仍需核对两台设备的配对码。",
                "解除屏蔽",
            ),
            Review::One(_, name, _) => (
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
            .max_h(px(height - 18.))
            .overflow_y_scroll()
            .p(px(16.))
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
            .child(ui.text(subject).truncate())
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
