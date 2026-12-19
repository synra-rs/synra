//! A renderer is chosen by the host, before loading any guest code.
//! Component support never substitutes for a capability grant.
use super::State;
use synra_plugin_api::manifest::{NativeView, ViewComponents, ViewFeature};

#[derive(Clone, Copy)]
pub(super) struct Renderer {
    pub(super) language: crate::Language,
    mobile: bool,
    touch: bool,
}

impl State {
    pub(super) fn renderer(&self) -> Renderer {
        let touch = self.mobile_input();
        Renderer {
            language: self.appearance.language(),
            mobile: touch || super::HOST_KIND == "mobile",
            touch,
        }
    }
}

impl Renderer {
    #[cfg(test)]
    pub(super) fn desktop() -> Self {
        Self {
            language: crate::Language::Chinese,
            mobile: false,
            touch: false,
        }
    }

    pub(super) fn kind(self) -> &'static str {
        if self.mobile { "mobile" } else { "desktop" }
    }

    pub(super) fn negotiate(self, view: &NativeView) -> Result<ViewComponents, &'static str> {
        let components = if self.mobile {
            view.components.mobile
        } else {
            view.components.desktop
        };
        if components.contains(ViewFeature::GestureSurface) && !self.touch {
            return Err("gestureSurface");
        }
        Ok(components)
    }

    pub(super) fn missing(self, view: Option<&NativeView>) -> Option<&'static str> {
        self.negotiate(view?).err()
    }
}
