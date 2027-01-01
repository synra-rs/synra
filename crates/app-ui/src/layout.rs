//! Measurements are in GPUI logical pixels after system insets.
use gpui::{Window, px};

#[derive(Clone, Copy, Default)]
pub(crate) struct Layout {
    pub compact: bool,
    pub short: bool,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    pub fn read(window: &Window) -> Self {
        let size = window.viewport_size();
        Self::measure(
            size.width.into(),
            size.height.into(),
            window.rem_size().into(),
        )
    }

    fn measure(width: f32, height: f32, em: f32) -> Self {
        // Leave room for the narrow rail, two panel gutters, and both panes.
        let rail = 80.;
        let padding = 32.;
        let gap = 16.;
        let list = 350_f32.max(21. * em);
        let detail = 332_f32.max(20. * em);
        Self {
            width,
            height,
            compact: width < rail + padding + list + gap + detail || height < 480.,
            short: height < 540.,
        }
    }

    pub fn modal_width(self, preferred: f32) -> gpui::Pixels {
        px((self.width - 24.).max(1.).min(preferred))
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;

    #[test]
    fn navigation_accounts_for_available_room_and_text_size() {
        assert!(Layout::measure(390., 820., 16.).compact);
        assert!(Layout::measure(840., 390., 16.).compact);
        assert!(!Layout::measure(860., 620., 16.).compact);
        assert!(Layout::measure(860., 620., 20.).compact);
        assert!(!Layout::measure(1100., 680., 20.).compact);
    }
}
