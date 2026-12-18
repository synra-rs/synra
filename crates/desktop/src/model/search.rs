//! The palette only describes navigation. No host commands are representable here.
use super::{Devices, installed::Installed};
use crate::workspace::Page;
use synra_host::{DeviceId, Language, PluginKey, PluginLibrary};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Appearance,
    Name,
    Retention,
    Publishers,
    Updates,
    Diagnostics,
    #[cfg(windows)]
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Page(Page),
    Setting(Section),
    Device(DeviceId),
    Plugin(PluginKey),
}

impl Target {
    pub fn page(&self) -> Page {
        match self {
            Self::Page(page) => *page,
            Self::Setting(_) => Page::Settings,
            Self::Device(_) => Page::Devices,
            Self::Plugin(_) => Page::Plugins,
        }
    }

    pub fn group(&self, lang: Language) -> &'static str {
        match self {
            Self::Page(_) => lang.text("页面", "Page"),
            Self::Setting(_) => lang.text("设置", "Setting"),
            Self::Device(_) => lang.text("设备", "Device"),
            Self::Plugin(_) => lang.text("插件", "Plugin"),
        }
    }

    pub fn label(&self, lang: Language) -> &'static str {
        match self {
            Self::Page(Page::Home) => lang.text("首页", "Home"),
            Self::Page(Page::Devices) => lang.text("设备", "Devices"),
            Self::Page(Page::Plugins) => lang.text("插件", "Plugins"),
            Self::Page(Page::Settings) => lang.text("本机设置", "Settings"),
            Self::Setting(Section::Name) => lang.text("本机名称", "Device name"),
            Self::Setting(Section::Retention) => crate::workspace::Field::Retention.label(lang),
            Self::Setting(Section::Appearance) => lang.text("主题与语言", "Theme and language"),
            Self::Setting(Section::Publishers) => lang.text("发布者密钥", "Publisher keys"),
            Self::Setting(Section::Updates) => {
                lang.text("插件更新与来源", "Plugin updates and sources")
            }
            Self::Setting(Section::Diagnostics) => lang.text("运行诊断", "Diagnostics"),
            #[cfg(windows)]
            Self::Setting(Section::System) => {
                lang.text("系统入口与登录启动", "Windows integration and startup")
            }
            _ => "",
        }
    }
}

pub(crate) struct Hit {
    pub target: Target,
    /// Only for rendering. Confirmation never uses a position to resolve identity.
    pub row: usize,
}

#[derive(Default)]
pub(crate) struct SettingsAccess {
    pub system: bool,
    pub rename: bool,
    pub retention: bool,
}

#[derive(Default)]
pub(crate) struct Results {
    pub hits: Vec<Hit>,
    pub active: Option<usize>,
}

impl Results {
    pub fn find(
        text: &str,
        devices: &Devices,
        installed: &Installed,
        library: Option<&PluginLibrary>,
        settings: SettingsAccess,
    ) -> Self {
        let query = text.trim().to_lowercase();
        let mut hits = Vec::new();
        if !query.is_empty() {
            if let Some(library) = library.filter(|p| p.ready) {
                hits.extend(installed.matching(&query).filter_map(|row| {
                    let plugin = library.installed.get(row)?;
                    Some(Hit {
                        target: Target::Plugin(plugin.key.clone()),
                        row,
                    })
                }));
            }
            hits.extend(devices.matching(&query).map(|(row, device)| Hit {
                target: Target::Device(device.device_id),
                row,
            }));
        }

        let mut add = |target: Target| {
            if query.is_empty()
                || [Language::Chinese, Language::English]
                    .iter()
                    .any(|&lang| target.label(lang).to_lowercase().contains(&query))
            {
                hits.push(Hit { target, row: 0 });
            }
        };
        for page in [Page::Home, Page::Devices, Page::Plugins, Page::Settings] {
            add(Target::Page(page));
        }
        if settings.rename {
            add(Target::Setting(Section::Name));
        }
        if settings.retention {
            add(Target::Setting(Section::Retention));
        }
        for section in [
            Section::Appearance,
            Section::Publishers,
            Section::Updates,
            Section::Diagnostics,
        ] {
            add(Target::Setting(section));
        }
        #[cfg(windows)]
        if settings.system {
            add(Target::Setting(Section::System));
        }
        #[cfg(not(windows))]
        let _ = settings.system;
        let active = (!hits.is_empty()).then_some(0);
        Self { hits, active }
    }

    pub fn selected(&self) -> Option<&Target> {
        Some(&self.hits.get(self.active?)?.target)
    }

    pub fn preserve(&mut self, previous: &Self) {
        self.active = previous
            .selected()
            .and_then(|target| self.hits.iter().position(|hit| hit.target == *target));
    }

    pub fn step(&mut self, forward: bool) {
        let len = self.hits.len();
        if len == 0 {
            return;
        }
        self.active = Some(match (self.active, forward) {
            (None, true) => 0,
            (None, false) => len - 1,
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn results(query: &str, devices: &Devices) -> Results {
        Results::find(
            query,
            devices,
            &Installed::default(),
            None,
            SettingsAccess {
                rename: true,
                ..Default::default()
            },
        )
    }

    #[test]
    fn audit_queries_require_the_profile_setting_to_be_editable() {
        for query in ["保留天数", "audit retention"] {
            let devices = Devices::default();
            assert!(results(query, &devices).hits.is_empty());
            let matches = Results::find(
                query,
                &devices,
                &Installed::default(),
                None,
                SettingsAccess {
                    retention: true,
                    ..Default::default()
                },
            );
            assert_eq!(
                matches.selected(),
                Some(&Target::Setting(Section::Retention))
            );
        }
    }

    #[test]
    fn navigation_is_bilingual_and_does_not_depend_on_plugin_loading() {
        let devices = Devices::default();
        let mut menu = results("", &devices);
        assert_eq!(menu.selected(), Some(&Target::Page(Page::Home)));
        menu.step(false);
        assert_eq!(
            menu.selected(),
            Some(&Target::Setting(Section::Diagnostics))
        );
        menu.step(true);
        assert_eq!(menu.active, Some(0));
        for query in ["诊断", " DIAGNOSTICS "] {
            assert_eq!(
                results(query, &devices).selected(),
                Some(&Target::Setting(Section::Diagnostics))
            );
        }
        let mut empty = results("no-such-name", &devices);
        empty.step(false);
        assert!(empty.selected().is_none());
    }

    #[test]
    fn hidden_devices_are_searchable_and_deletion_does_not_select_a_namesake() {
        let mut rows = synra_host::Catalog::Sample(3)
            .load(&AtomicBool::new(false))
            .unwrap();
        for row in &mut rows {
            row.display_name = "Studio".into();
        }
        let id = rows[0].device_id;
        let mut devices = Devices::default();
        devices.replace(rows.clone());
        devices.search("hidden");
        let first = results("studio", &devices);
        assert_eq!(first.selected(), Some(&Target::Device(id)));
        rows.reverse();
        devices.replace(rows.clone());
        let mut next = results("studio", &devices);
        next.preserve(&first);
        assert_eq!(next.active, Some(2));
        rows.pop();
        devices.replace(rows);
        let mut after = results("studio", &devices);
        after.preserve(&next);
        assert!(after.selected().is_none());
        after.step(true);
        assert_eq!(after.active, Some(0));
    }
}
