//! Resolve again after a deferred settings save. A stale hit cannot start a command.
use super::{Source, Workspace};
use crate::{
    model::{
        Filter,
        search::{Section, Target},
    },
    workspace::Page,
};
use gpui::{Context, Window};

impl Workspace {
    pub(crate) fn follow_target(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.target_exists(&target) {
            let lang = crate::language::language(cx);
            self.search_notice = Some(lang.text(
                "搜索目标已变化，请重新搜索。",
                "That result changed. Please search again.",
            ));
            self.focus_page(window, cx);
            cx.notify();
            return;
        }
        if self.page == Page::Settings && !self.leave_settings(target.clone(), cx) {
            self.focus_page(window, cx);
            return;
        }
        self.enter_page(target.page(), window, cx);
        match target {
            Target::Page(_) => (),
            Target::Device(id) => {
                self.field.update(cx, |field, cx| field.clear_search(cx));
                self.devices.set_filter(Filter::All);
                self.devices.search("");
                self.devices.select(id);
                self.device_detail = Some(id);
                self.show_selection();
                self.list_focus.focus(window, cx);
            }
            Target::Plugin(key) => {
                self.plugins.clear_draft();
                self.plugins.show_installed();
                self.plugins.error = None;
                self.installed.reveal(key.id.to_string(), cx);
                self.plugin_detail_key = Some(key);
                self.installed.list.focus(window, cx);
            }
            Target::Setting(section) => match section {
                Section::Retention => {
                    self.edit_profile(crate::workspace::Field::Retention, window, cx)
                }
                Section::Name => self.edit_name(window, cx),
                Section::Appearance => (),
                Section::Publishers => self.publisher_page(Some(0), window, cx),
                Section::Updates => self.open_updates(window, cx),
                Section::Diagnostics => self.open_diagnostics(window, cx),
                #[cfg(windows)]
                Section::System => self.show_system(true, window, cx),
            },
        }
        cx.notify();
    }

    fn target_exists(&self, target: &Target) -> bool {
        let Source::Live(_, slot) = &self.source else {
            return false;
        };
        let (Some(host), Some(view)) = (slot.get(), &self.live.snapshot) else {
            return matches!(target, Target::Page(_));
        };
        let current = host.snapshot();
        match target {
            Target::Device(id) => {
                let shown = view.devices.iter().find(|d| d.device_id == *id);
                let latest = current.devices.iter().find(|d| d.device_id == *id);
                current.epoch == view.epoch
                    && shown.zip(latest).is_some_and(|(a, b)| {
                        // Transfer progress and discovery timestamps change independently.
                        a.display_name == b.display_name
                            && a.platform == b.platform
                            && a.paired == b.paired
                            && a.blocked == b.blocked
                            && a.online == b.online
                    })
            }
            Target::Plugin(key) => {
                current.epoch == view.epoch
                    && !self.plugins.busy()
                    && [&current.plugins, &view.plugins].iter().all(|lib| {
                        lib.ready
                            && lib.review.is_none()
                            && lib.installed.iter().any(|p| p.key == *key)
                    })
            }
            Target::Setting(Section::Retention) => {
                current.plugins.ready && view.plugins.ready && !self.live.recovery.plugins_paused()
            }
            Target::Setting(Section::Name) => !current.name_overridden,
            _ => true,
        }
    }
}
