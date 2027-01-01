use super::*;
use crate::diagnostics::metadata::EventDialog;
use gpui::{Focusable, KeyDownEvent, Role};

impl Workspace {
    pub(super) fn event_dialog(&self, dialog: &EventDialog, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let heading = lang.text("事件信息", "Event info");
        let description = dialog.entry.event.describe_in(lang);
        let fields = column()
            .p(px(14.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(rgb(ui.raised))
            .children(dialog.fields(lang).map(|(name, value)| {
                row()
                    .justify_between()
                    .child(ui.caption(name))
                    .child(ui.text(value))
            }));
        let copied = dialog.copied;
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
            .track_focus(&dialog.copy)
            .on_click(cx.listener(|this, _, _, cx| this.copy_event(cx)));
        let close = ui
            .button(
                "close-event",
                lang.text("关闭", "Close"),
                ButtonStyle::Primary,
            )
            .track_focus(&dialog.close)
            .on_click(cx.listener(|this, _, window, cx| this.close_event(window, cx)));
        modal_layer(
            panel(ui)
                .id("diagnostic-event")
                .role(Role::Dialog)
                .aria_label(heading)
                .aria_description(dialog.summary(lang))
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

    fn copy_event(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.settings.event {
            dialog.copy_entry(cx);
            cx.notify();
        }
    }

    fn close_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.event = None;
        if let Some(log) = &self.settings.diagnostics {
            log.read(cx).search.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn event_dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &self.settings.event else {
            return;
        };
        let key = &event.keystroke;
        if !event.is_held {
            match key.key.as_str() {
                "escape" => self.close_event(window, cx),
                "tab" if dialog.close.is_focused(window) => dialog.copy.focus(window, cx),
                "tab" => dialog.close.focus(window, cx),
                "c" if key.modifiers.secondary(cx) => self.copy_event(cx),
                "enter" | "space" if dialog.copy.is_focused(window) => self.copy_event(cx),
                "enter" | "space" if dialog.close.is_focused(window) => {
                    self.close_event(window, cx)
                }
                _ => (),
            }
        }
        cx.stop_propagation();
    }
}
