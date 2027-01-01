//! Actions available only on the main workspace. A guest window does not
//! install this key context or receive handlers for these host operations.
use super::{Page, Workspace};
use gpui::{App, Context, Div, Focusable, Global, KeyBinding, Window, actions, prelude::*};

actions!(synra, [OpenSearch, SaveSettings]);

struct Installed;
impl Global for Installed {}

pub(super) fn install(cx: &mut App) {
    if cx.has_global::<Installed>() {
        return;
    }
    let context = Some("SynraWorkspace");
    let mac = cfg!(target_os = "macos");
    cx.bind_keys([
        KeyBinding::new(if mac { "cmd-k" } else { "ctrl-k" }, OpenSearch, context),
        KeyBinding::new(if mac { "cmd-s" } else { "ctrl-s" }, SaveSettings, context),
    ]);
    cx.set_global(Installed);
}

impl Workspace {
    pub(crate) fn workspace_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.key_context("SynraWorkspace")
            .on_action(cx.listener(Self::search_action))
            .on_action(cx.listener(Self::save_action))
    }

    pub(super) fn composing(&self, window: &Window, cx: &App) -> bool {
        (self.page == Page::Devices && self.field.read(cx).composing())
            || (self.page == Page::Plugins && self.installed.composing(window, cx))
            || (self.page == Page::Plugins
                && self.plugins.discover.as_ref().is_some_and(|b| {
                    b.open
                        && b.field.focus_handle(cx).is_focused(window)
                        && b.field.read(cx).composing()
                }))
            || self.settings.composing(cx)
            || self.plugins.editors.composing(window, cx)
    }

    fn accepts_workspace_action(&self, window: &Window, cx: &App) -> bool {
        self.guest.is_none()
            && self.palette.is_none()
            && self.live.incoming.is_none()
            && self.settings.event.is_none()
            && self.live.confirm.is_none()
            && !self.composing(window, cx)
    }

    pub(crate) fn search_action(
        &mut self,
        _: &OpenSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.accepts_workspace_action(window, cx) {
            self.open_palette(window, cx);
        }
    }

    pub(crate) fn save_action(
        &mut self,
        _: &SaveSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page == Page::Settings && self.accepts_workspace_action(window, cx) {
            self.save_draft(window, cx);
        }
    }
}
