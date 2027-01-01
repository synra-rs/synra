use super::*;

pub(super) fn panel(entries: Vec<MenuEntry>, menu: &Entity<State>, w: &Window, cx: &App) -> Div {
    let ui = current(cx);
    let mut content = column()
        .id("options")
        .debug_selector(|| "action-panel".into())
        .w(px(196.))
        .max_h(px(
            (f32::from(w.viewport_size().height) - 20.).clamp(44., 360.)
        ))
        .overflow_y_scroll()
        .p_1()
        .rounded(px(12.))
        .bg(rgb(ui.raised))
        .shadow_lg()
        .border_1()
        .border_color(rgb(ui.line))
        .occlude()
        .on_hover({
            let menu = menu.clone();
            move |inside, _, cx| menu.update(cx, |s, cx| s.hover(false, *inside, cx))
        })
        .on_mouse_down_out({
            let menu = menu.clone();
            move |event, w, cx| {
                menu.update(cx, |s, cx| {
                    if !s.trigger_bounds.contains(&event.position) {
                        s.close(w, cx)
                    }
                })
            }
        });
    for (index, entry) in entries.into_iter().enumerate() {
        if entry.separator && index > 0 {
            content = content.child(div().my(px(4.)).h(px(1.)).bg(rgb(ui.line)));
        }
        let label = ui
            .text(entry.label)
            .when(entry.enabled && entry.danger, |text| {
                text.text_color(rgb(ui.danger))
            });
        let state = menu.clone();
        let item = ui
            .row_button(
                ("entry", index),
                entry.label,
                row()
                    .px_3()
                    .h(px(if crate::metrics::touch(w, cx) {
                        crate::metrics::TOUCH_HEIGHT
                    } else {
                        36.
                    }))
                    .child(label),
                entry.enabled,
            )
            .track_focus(&state.read(cx).items[index])
            .flex_none()
            .tab_stop(false)
            .on_click(move |event, w, cx| {
                state.update(cx, |s, cx| s.close(w, cx));
                (entry.run)(event, w, cx);
            });
        content = content.child(item);
    }
    div().pt(px(6.)).child(content)
}
