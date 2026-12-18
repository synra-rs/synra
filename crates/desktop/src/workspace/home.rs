use super::{Page, Source, Workspace};
use crate::model::{home::Guide, installed::Filter, search::Target};
use gpui::{Context, Window};
use synra_host::{PluginAction, PluginKey};

impl Workspace {
    pub(crate) fn favorite_action(
        &mut self,
        key: &PluginKey,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let (Some(view), Some(host)) = (&self.live.snapshot, slot.get()) else {
            return;
        };
        let current = host.snapshot();
        if self.page != Page::Home
            || self.palette.is_some()
            || self.plugins.busy()
            || view.epoch != current.epoch
            || view.pairing.is_some()
            || current.pairing.is_some()
            || view.plugins.revision != current.plugins.revision
            || current.plugins.review.is_some()
        {
            return;
        }
        let Some(card) = current
            .plugins
            .installed
            .iter()
            .find(|p| p.key == *key && p.favorite && p.has_view)
        else {
            return;
        };
        if remove {
            if !self.live.recovery.plugins_paused() {
                self.focus_page(window, cx);
                self.plugin_command(PluginAction::Favorite(key.clone(), false), cx);
            }
            return;
        }
        let open =
            card.active && card.approved && card.enabled && !self.live.recovery.plugins_paused();
        self.follow_target(Target::Plugin(key.clone()), window, cx);
        if open && self.page == Page::Plugins {
            self.focus_page(window, cx);
            self.open_surface(key.clone(), cx);
        }
    }

    pub(crate) fn home_step(
        &mut self,
        expected: &Guide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Home || self.palette.is_some() || &self.home_model.guide != expected {
            return;
        }
        match expected {
            Guide::Connect | Guide::Offline => self.navigate(Page::Devices, window, cx),
            Guide::DeviceError => self.refresh(cx),
            Guide::Waiting | Guide::Ready => (),
            _ if self.plugins.busy() => (),
            Guide::PluginError => {
                self.focus_page(window, cx);
                self.plugin_command(PluginAction::Refresh, cx);
            }
            Guide::Review(key) => self.follow_target(Target::Plugin(key.clone()), window, cx),
            Guide::Install | Guide::Pending | Guide::Manage => {
                self.navigate(Page::Plugins, window, cx);
                self.plugins.show_installed();
                self.plugins.error = None;
                self.reset_installed(window, cx);
                if *expected == Guide::Pending {
                    self.filter_installed(Filter::Pending, window, cx);
                } else {
                    self.focus_page(window, cx);
                }
            }
        }
    }
}
