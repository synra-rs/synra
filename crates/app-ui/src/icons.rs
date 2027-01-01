use gpui::{Div, prelude::*, px, rgb};
use synra_ui::{palette::*, row};
#[derive(Clone, Copy)]
pub enum Icon {
    Home,
    Devices,
    Plugins,
    Settings,
    Search,
    Refresh,
    Transfer,
    Keyboard,
    Back,
    Forward,
    Close,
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
            Self::Transfer => include_bytes!("../assets/icons/transfer.svg"),
            Self::Keyboard => include_bytes!("../assets/icons/keyboard.svg"),
            Self::Forward => include_bytes!("../assets/icons/forward.svg"),
            Self::Back => include_bytes!("../assets/icons/back.svg"),
            Self::Close => include_bytes!("../assets/icons/close.svg"),
            Self::Search => include_bytes!("../assets/icons/search.svg"),
            Self::Refresh => include_bytes!("../assets/icons/refresh.svg"),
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

impl From<synra_host::ActionIcon> for Icon {
    fn from(icon: synra_host::ActionIcon) -> Self {
        use synra_host::ActionIcon;
        match icon {
            ActionIcon::Application => Self::Plugins,
            ActionIcon::ArrowLeftRight => Self::Transfer,
            ActionIcon::Folder => Self::Folder,
            ActionIcon::Keyboard => Self::Keyboard,
        }
    }
}
