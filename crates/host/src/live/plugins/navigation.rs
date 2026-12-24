//! Resolve static navigation from the same verified manifest as the plugin
//! page. Slot types determine the only legal destination, never a guest string.
use super::renderer::Renderer;
pub use synra_plugin_api::manifest::ActionIcon;
use synra_plugin_api::{
    Manifest,
    manifest::{ActionCommand, ActionPlatform},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortcut {
    pub id: String,
    pub title: String,
    pub icon: ActionIcon,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Navigation {
    /// Opens the declaring plugin's page.
    pub home: Option<Shortcut>,
    /// Opens the host inbox. Contents stay on the host side.
    pub inbox: Option<Shortcut>,
    pub(crate) default_visible: bool,
    /// Dense zero-based index among visible favorites in this profile.
    pub position: Option<u32>,
}

impl Navigation {
    pub(super) fn resolve(manifest: &Manifest, renderer: Renderer) -> Self {
        let platform = if renderer.kind() == "mobile" {
            ActionPlatform::Mobile
        } else {
            ActionPlatform::Desktop
        };
        let lookup = |command| {
            let (entry, title) =
                manifest.slot_action(command, platform, renderer.language.code())?;
            Some((
                Shortcut {
                    id: entry.id.clone(),
                    title: title.to_owned(),
                    icon: entry.icon,
                },
                entry.default_visible,
            ))
        };
        let home = lookup(ActionCommand::Open);
        Self {
            default_visible: home.as_ref().is_some_and(|(_, default)| *default),
            home: home.map(|(entry, _)| entry),
            inbox: lookup(ActionCommand::OpenInbox).map(|(entry, _)| entry),
            position: None,
        }
    }
}
