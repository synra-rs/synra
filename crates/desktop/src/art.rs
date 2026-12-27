//! Local brand assets and device illustrations.
use gpui::{Div, div, prelude::*, px, rgb};
use synra_ui::{column, palette::*, row};

use std::sync::{Arc, LazyLock};

pub fn logo(size: f32) -> Div {
    static MARK: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/synra.png").to_vec(),
        ))
    });
    div()
        .flex_none()
        .size(px(size))
        .child(gpui::img(MARK.clone()).size_full())
}

#[derive(Clone, Copy)]
pub enum Icon {
    Home,
    Devices,
    Plugins,
    Settings,
    Search,
    Laptop,
    Connect,
    Folder,
}

impl Icon {
    pub fn draw(self, size: f32, color: u32) -> gpui::Svg {
        let data: &[u8] = match self {
            Self::Home => include_bytes!("../assets/icons/home.svg"),
            Self::Devices => include_bytes!("../assets/icons/devices.svg"),
            Self::Plugins => include_bytes!("../assets/icons/application.svg"),
            Self::Settings => include_bytes!("../assets/icons/settings.svg"),
            Self::Search => include_bytes!("../assets/icons/search.svg"),
            Self::Laptop => include_bytes!("../assets/icons/laptop.svg"),
            Self::Connect => include_bytes!("../assets/icons/connect.svg"),
            Self::Folder => include_bytes!("../assets/icons/folder.svg"),
        };
        gpui::svg()
            .data(data)
            .size(px(size))
            .flex_none()
            .text_color(rgb(color))
    }

    pub fn tile(self, ui: &Palette) -> Div {
        row()
            .size(px(44.))
            .flex_none()
            .justify_center()
            .rounded(px(8.))
            .bg(rgb(ui.selected))
            .child(self.draw(23., ui.lilac))
    }
}

fn phone(platform: &str) -> bool {
    matches!(
        platform.to_lowercase().as_str(),
        "ios" | "android" | "ipados"
    )
}

pub(crate) fn hardware(ui: &Palette, platform: &str, large: bool) -> Div {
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
        .when(!mobile && large, |el| el.justify_center().child(logo(34.)));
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
