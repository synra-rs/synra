use super::TextField;
use crate::palette::*;
use gpui::{
    Bounds, ElementInputHandler, Entity, Pixels, ShapedLine, TextAlign, TextRun, canvas, div, fill,
    point, prelude::*, px, rgb, rgba, size,
};

pub(super) struct Layout {
    pub line: ShapedLine,
    pub left: Pixels,
}

impl Layout {
    pub fn x(&self, index: usize) -> Pixels {
        self.left + self.line.x_for_index(index)
    }
}

pub(super) fn lens(ui: &'static Palette) -> impl IntoElement {
    div()
        .relative()
        .size(px(16.))
        .flex_none()
        .child(
            div()
                .size(px(12.))
                .border_2()
                .border_color(rgb(ui.muted))
                .rounded_full(),
        )
        .children((0..4).map(|i| {
            div()
                .absolute()
                .size(px(2.))
                .left(px(10. + i as f32))
                .top(px(10. + i as f32))
                .bg(rgb(ui.muted))
        }))
}

pub(super) fn line(field: Entity<TextField>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let ui = current(cx);
            let state = field.read(cx);
            let focus = state.focus.clone();
            let buffer = &state.buffer;
            let empty = buffer.text.is_empty();
            let display = if empty {
                state.label.clone()
            } else {
                buffer.text.clone().into()
            };
            let style = window.text_style();
            let run = TextRun {
                len: display.len(),
                font: style.font(),
                color: rgb(if empty { ui.muted } else { ui.ink }).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(display, px(14.), &[run], None);
            let caret = shaped.x_for_index(buffer.caret);
            let shift = (caret + px(2.) - bounds.size.width).max(px(0.));
            let layout = Layout {
                line: shaped,
                left: bounds.left() - shift,
            };
            let focused = focus.is_focused(window);
            if focused {
                let selection = buffer.selection();
                if selection.is_empty() {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(layout.left + caret, bounds.top()),
                            size(px(1.5), bounds.size.height),
                        ),
                        rgb(ui.lilac),
                    ));
                } else {
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(layout.x(selection.start), bounds.top()),
                            point(layout.x(selection.end), bounds.bottom()),
                        ),
                        rgba(ui.selection),
                    ));
                }
                if let Some(mark) = &buffer.marked {
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(layout.x(mark.start), bounds.bottom() - px(1.)),
                            point(layout.x(mark.end), bounds.bottom()),
                        ),
                        rgb(ui.lilac),
                    ));
                }
            }
            let _ = layout.line.paint(
                point(layout.left, bounds.top()),
                bounds.size.height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            window.handle_input(&focus, ElementInputHandler::new(bounds, field.clone()), cx);
            field.update(cx, |view, _| view.layout = Some(layout));
        },
    )
    .w_full()
    .h(px(22.))
}
