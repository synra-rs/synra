//! One semantic palette for the application, plugin controls and custom paint.
use gpui::{App, Global};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Global for Appearance {}

pub fn current(cx: &App) -> &'static Palette {
    match cx.try_global::<Appearance>().copied().unwrap_or_default() {
        Appearance::Dark => &DARK,
        Appearance::Light => &LIGHT,
    }
}

pub struct Palette {
    pub screen: u32,
    pub surface: u32,
    pub raised: u32,
    pub selected: u32,
    pub line: u32,
    pub ink: u32,
    pub muted: u32,
    pub primary: u32,
    pub primary_deep: u32,
    pub lilac: u32,
    pub ok: u32,
    pub warn: u32,
    pub danger: u32,
    pub good_surface: u32,
    pub warn_surface: u32,
    pub selected_hover: u32,
    pub action_hover: u32,
    pub row_hover: u32,
    pub on_primary: u32,
    pub illustration: u32,
    pub selection: u32,
}

pub const DARK: Palette = Palette {
    screen: 0x121018,
    surface: 0x1c1825,
    raised: 0x272233,
    selected: 0x36284f,
    line: 0x40394e,
    ink: 0xf3eef8,
    muted: 0xbcb3ca,
    primary: 0xb8a5ff,
    primary_deep: 0xa48ce8,
    lilac: 0xc7b7ff,
    ok: 0x82cba6,
    warn: 0xebba73,
    danger: 0xff9aa7,
    good_surface: 0x1d392e,
    warn_surface: 0x403022,
    selected_hover: 0x493761,
    action_hover: 0xa48ce8,
    row_hover: 0x2d253e,
    on_primary: 0x21133a,
    illustration: 0xc7b7ff,
    selection: 0xb8a5ff65,
};

pub const LIGHT: Palette = Palette {
    screen: 0xf5f4f8,
    surface: 0xffffff,
    raised: 0xedeaf3,
    selected: 0xe9e1fa,
    line: 0xdad6e1,
    ink: 0x211b2d,
    muted: 0x5e576b,
    primary: 0x5e43c4,
    primary_deep: 0x4a33a4,
    lilac: 0x5136ab,
    ok: 0x226548,
    warn: 0x83510a,
    danger: 0xa12b3e,
    good_surface: 0xe1f3e9,
    warn_surface: 0xfff0d7,
    selected_hover: 0xdcd1f5,
    action_hover: 0x4a33a4,
    row_hover: 0xf0ebfa,
    on_primary: 0xffffff,
    illustration: 0x5136ab,
    selection: 0x5e43c442,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: u32) -> f64 {
        let channel = |shift: u32| {
            let x = f64::from((color >> shift) & 255) / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(ink: u32, surface: u32, minimum: f64) {
        let (a, b) = (luminance(ink), luminance(surface));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(ratio >= minimum, "{ink:06x} on {surface:06x} = {ratio:.2}");
    }

    #[test]
    fn body_status_and_action_labels_remain_legible() {
        for c in [DARK, LIGHT] {
            for bg in [c.screen, c.surface, c.raised, c.selected, c.row_hover] {
                for ink in [c.ink, c.muted, c.lilac, c.danger, c.warn] {
                    contrast(ink, bg, 4.5);
                }
            }
            contrast(c.ok, c.good_surface, 4.5);
            contrast(c.warn, c.warn_surface, 4.5);
            contrast(c.ink, c.selected_hover, 4.5);
            contrast(c.on_primary, c.primary, 4.5);
            contrast(c.on_primary, c.primary_deep, 4.5);
            contrast(c.on_primary, c.action_hover, 4.5);
            contrast(c.primary, c.screen, 3.);
        }
    }
}
