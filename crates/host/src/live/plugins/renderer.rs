//! A renderer is chosen by the host, before loading any guest code.
//! Component support never substitutes for a capability grant.
use super::State;
use synra_plugin_api::manifest::{NativeView, ViewComponents, ViewFeature};

#[derive(Clone, Copy)]
pub(super) enum Renderer {
    Desktop,
    Mobile { touch: bool },
}

impl State {
    pub(super) fn renderer(&self) -> Renderer {
        let touch = self.mobile_input();
        if touch || super::HOST_KIND == "mobile" {
            Renderer::Mobile { touch }
        } else {
            Renderer::Desktop
        }
    }
}

impl Renderer {
    pub(super) fn kind(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Mobile { .. } => "mobile",
        }
    }

    pub(super) fn negotiate(self, view: &NativeView) -> Result<ViewComponents, &'static str> {
        let components = match self {
            Self::Mobile { .. } => view.components.mobile,
            Self::Desktop => view.components.desktop,
        };
        if components.contains(ViewFeature::GestureSurface)
            && !matches!(self, Self::Mobile { touch: true })
        {
            return Err("gestureSurface");
        }
        Ok(components)
    }

    pub(super) fn missing(self, view: Option<&NativeView>) -> Option<&'static str> {
        self.negotiate(view?).err()
    }
}
