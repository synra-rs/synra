//! Small vector illustrations made from GPUI geometry, with no external assets.
use gpui::{Div, div, prelude::*, px, rgb};
use synra_ui::{column, palette::*, row};

pub fn logo(ui: &Palette) -> Div {
    row()
        .relative()
        .justify_center()
        .size(px(34.))
        .rounded(px(10.))
        .bg(rgb(ui.primary_deep))
        .child(
            div()
                .absolute()
                .left(px(6.))
                .top(px(7.))
                .size(px(14.))
                .rounded_full()
                .border_3()
                .border_color(rgb(ui.on_primary)),
        )
        .child(
            div()
                .absolute()
                .right(px(6.))
                .bottom(px(7.))
                .size(px(14.))
                .rounded_full()
                .border_3()
                .border_color(rgb(0xc9baff)),
        )
}

fn phone(platform: &str) -> bool {
    matches!(
        platform.to_lowercase().as_str(),
        "ios" | "android" | "ipados"
    )
}

fn hardware(ui: &Palette, platform: &str, large: bool) -> Div {
    let mobile = phone(platform);
    let s = if large { 4. } else { 1. };
    let ink = if large { ui.illustration } else { ui.lilac };
    let (width, height) = if mobile { (13., 21.) } else { (22., 15.) };
    let panel = column()
        .justify_between()
        .items_center()
        .w(px(width * s))
        .h(px(height * s))
        .border(px(if large { 3. } else { 1.5 }))
        .rounded(px(if mobile { 3. * s } else { 2. * s }))
        .border_color(rgb(ink))
        .bg(rgb(ui.selected))
        .when(mobile, |el| {
            el.child(
                div()
                    .mt(px(s))
                    .w(px(4. * s))
                    .h(px(s))
                    .rounded_full()
                    .bg(rgb(ink)),
            )
            .child(
                div()
                    .mb(px(s))
                    .w(px(5. * s))
                    .h(px(s))
                    .rounded_full()
                    .bg(rgb(ink)),
            )
        })
        .when(!mobile && large, |el| el.justify_center().child(logo(ui)));
    column()
        .items_center()
        .justify_center()
        .child(panel)
        .when(!mobile, |el| {
            el.child(div().w(px(2. * s)).h(px(3. * s)).bg(rgb(ink)))
                .child(
                    div()
                        .w(px(11. * s))
                        .h(px(1.5 * s))
                        .rounded_full()
                        .bg(rgb(ink)),
                )
        })
}

pub fn thumbnail(ui: &Palette, platform: &str) -> Div {
    row()
        .size(px(40.))
        .rounded(px(11.))
        .justify_center()
        .flex_none()
        .bg(rgb(ui.selected))
        .child(hardware(ui, platform, false))
}

pub fn illustration(ui: &Palette, platform: &str) -> Div {
    row()
        .w_full()
        .h(px(166.))
        .justify_center()
        .overflow_hidden()
        .child(
            row()
                .relative()
                .justify_center()
                .size(px(160.))
                .rounded_full()
                .border_1()
                .border_color(rgb(ui.line))
                .child(
                    row()
                        .size(px(130.))
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(ui.raised))
                        .child(hardware(ui, platform, true)),
                )
                .children(
                    [
                        (13., 31., ui.lilac),
                        (128., 132., ui.primary),
                        (147., 39., ui.ok),
                    ]
                    .map(|(x, y, color)| {
                        div()
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .size(px(7.))
                            .rounded_full()
                            .bg(rgb(color))
                    }),
                ),
        )
}
