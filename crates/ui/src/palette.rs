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
    screen: 0x0b0813,
    surface: 0x14101f,
    raised: 0x1c1630,
    selected: 0x2a2047,
    line: 0x2e2547,
    ink: 0xece7f8,
    muted: 0xaba1c4,
    primary: 0x7c5cff,
    primary_deep: 0x5b3fd6,
    lilac: 0xb9a5ff,
    ok: 0x5fd6a8,
    warn: 0xe8b055,
    danger: 0xff7676,
    good_surface: 0x16302d,
    warn_surface: 0x352821,
    selected_hover: 0x392b5c,
    action_hover: 0x7150e1,
    row_hover: 0x221a38,
    on_primary: 0xffffff,
    illustration: 0xd5c9ff,
    selection: 0x7c5cff70,
};

pub const LIGHT: Palette = Palette {
    screen: 0xf5f4fa,
    surface: 0xffffff,
    raised: 0xf0eef8,
    selected: 0xe8e2ff,
    line: 0xddd8eb,
    ink: 0x211b31,
    muted: 0x5c536f,
    primary: 0x6945da,
    primary_deep: 0x5735c9,
    lilac: 0x5434b4,
    ok: 0x136749,
    warn: 0x814608,
    danger: 0xb22b44,
    good_surface: 0xdff5eb,
    warn_surface: 0xfff0d7,
    selected_hover: 0xdbd2ff,
    action_hover: 0x4924ba,
    row_hover: 0xf1edff,
    on_primary: 0xffffff,
    illustration: 0x6041bc,
    selection: 0x6945da42,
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
            contrast(c.on_primary, c.primary_deep, 4.5);
            contrast(c.on_primary, c.action_hover, 4.5);
            contrast(c.primary, c.screen, 3.);
        }
    }
}
