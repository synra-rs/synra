use super::*;
use crate::diagnostics::metadata::EventDialog;
use gpui::{DismissEvent, EventEmitter, KeyDownEvent, Role};

impl EventEmitter<DismissEvent> for EventDialog {}

impl Render for EventDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let heading = lang.text("事件信息", "Event info");
        let description = self.entry.event.describe_in(lang);
        let fields = column()
            .p(px(14.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(rgb(ui.raised))
            .children(self.fields(lang).map(|(name, value)| {
                row()
                    .justify_between()
                    .child(ui.caption(name))
                    .child(ui.text(value))
            }));
        let copied = self.copied;
        let copy = ui
            .button(
                "copy-event",
                if copied {
                    lang.text("已复制", "Copied")
                } else {
                    lang.text("复制此事件", "Copy event")
                },
                ButtonStyle::Quiet,
            )
            .track_focus(&self.copy)
            .on_click(cx.listener(|this, _, _, cx| this.copy_event(cx)));
        let close = ui
            .button(
                "close-event",
                lang.text("关闭", "Close"),
                ButtonStyle::Primary,
            )
            .track_focus(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        modal_layer(
            panel(ui)
                .id("diagnostic-event")
                .role(Role::Dialog)
                .on_key_down(cx.listener(Self::key))
                .aria_label(heading)
                .aria_description(self.summary(lang))
                .w(px(476.))
                .shadow_lg()
                .p(px(synra_ui::metrics::DIALOG_PADDING))
                .gap(px(14.))
                .child(title(ui, heading))
                .child(
                    ui.text(description.message)
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(ui.caption(description.detail))
                .child(fields)
                .child(
                    row()
                        .gap(px(synra_ui::metrics::ACTION_GAP))
                        .justify_end()
                        .child(copy)
                        .child(close),
                ),
        )
    }
}

impl EventDialog {
    fn copy_event(&mut self, cx: &mut Context<Self>) {
        self.copy_entry(cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if !event.is_held {
            match key.key.as_str() {
                "escape" => cx.emit(DismissEvent),
                "tab" => synra_ui::overlay::cycle_focus(
                    &[&self.close, &self.copy],
                    key.modifiers.shift,
                    window,
                    cx,
                ),
                "c" if key.modifiers.secondary(cx) => self.copy_event(cx),
                // Enter and Space belong to the focused button on release.
                _ => (),
            }
        }
        cx.stop_propagation();
    }
}
