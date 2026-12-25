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
    /// An optional local action, usable only while rendered by this plugin.
    pub toolbar: Option<Shortcut>,
    pub(crate) toolbar_binding: Option<String>,
    /// The sole entry point for files from the OS share sheet.
    pub shared_file: Option<String>,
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
            toolbar: lookup(ActionCommand::Invoke).map(|(entry, _)| entry),
            toolbar_binding: manifest
                .slot_action(ActionCommand::Invoke, platform, renderer.language.code())
                .and_then(|(entry, _)| entry.binding.clone()),
            shared_file: manifest
                .runtime
                .view
                .as_ref()
                .and_then(|v| v.shared_file.clone())
                .filter(|_| {
                    manifest
                        .share_handlers
                        .iter()
                        .any(|handler| handler.kinds.iter().any(|kind| kind == "file"))
                }),
            position: None,
        }
    }
}
