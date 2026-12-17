//! Small vector illustrations made from GPUI geometry, with no external assets.
use gpui::{Div, div, prelude::*, px, rgb};
use synra_ui::{column, palette::*, row};

pub fn logo() -> Div {
    row()
        .relative()
        .justify_center()
        .size(px(34.))
        .rounded(px(10.))
        .bg(rgb(PRIMARY_DEEP))
        .child(
            div()
                .absolute()
                .left(px(6.))
                .top(px(7.))
                .size(px(14.))
                .rounded_full()
                .border_3()
                .border_color(rgb(INK)),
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

fn hardware(platform: &str, large: bool) -> Div {
    let mobile = phone(platform);
    let s = if large { 4. } else { 1. };
    let ink = if large { 0xd5c9ff } else { LILAC };
    let (width, height) = if mobile { (13., 21.) } else { (22., 15.) };
    let panel = column()
        .justify_between()
        .items_center()
        .w(px(width * s))
        .h(px(height * s))
        .border(px(if large { 3. } else { 1.5 }))
        .rounded(px(if mobile { 3. * s } else { 2. * s }))
        .border_color(rgb(ink))
        .bg(rgb(SELECTED))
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
        .when(!mobile && large, |el| el.justify_center().child(logo()));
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

pub fn thumbnail(platform: &str) -> Div {
    row()
        .size(px(40.))
        .rounded(px(11.))
        .justify_center()
        .flex_none()
        .bg(rgb(SELECTED))
        .child(hardware(platform, false))
}

pub fn illustration(platform: &str) -> Div {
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
                .border_color(rgb(LINE))
                .child(
                    row()
                        .size(px(130.))
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(RAISED))
                        .child(hardware(platform, true)),
                )
                .children(
                    [(13., 31., LILAC), (128., 132., PRIMARY), (147., 39., OK)].map(
                        |(x, y, color)| {
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(y))
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgb(color))
                        },
                    ),
                ),
        )
}
