//! The effective language is shared by guest imports and native presentation.
//! Only the desktop supplies OS preferences. Headless callers keep an explicit
//! deterministic fallback without querying the machine running their tests.
use anyhow::{Context, Result, ensure};
use synra_store::sqlite::now_ms;

use super::{Event, Host, Theme};

pub(super) const KEY: &str = "ui.locale";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Chinese,
    English,
}

impl Language {
    pub fn detect(tags: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        for tag in tags {
            let base = tag
                .as_ref()
                .split(['-', '_', '.'])
                .next()
                .unwrap_or_default();
            if base.eq_ignore_ascii_case("zh") {
                return Self::Chinese;
            }
            if base.eq_ignore_ascii_case("en") {
                return Self::English;
            }
        }
        Self::English
    }

    pub fn code(self) -> &'static str {
        self.text("zh-CN", "en")
    }

    pub fn text(self, chinese: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::Chinese => chinese,
            Self::English => english,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    System,
    Fixed(Language),
}

impl Locale {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "zh-CN" => Some(Self::Fixed(Language::Chinese)),
            "en" => Some(Self::Fixed(Language::English)),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Fixed(language) => language.code(),
        }
    }

    pub fn resolve(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::Fixed(language) => language,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StartupPreferences {
    pub system_language: Language,
    pub locale: Option<Locale>,
    pub system_dark: bool,
    pub theme: Option<Theme>,
}

impl StartupPreferences {
    pub fn language(self) -> Language {
        self.locale
            .unwrap_or_default()
            .resolve(self.system_language)
    }
}

impl Host {
    pub fn language(&self) -> Language {
        self.appearance.language()
    }

    pub fn locale(&self) -> Locale {
        *self.appearance.locale.lock()
    }

    pub fn locale_overridden(&self) -> bool {
        self.appearance.startup.locale.is_some()
    }

    pub fn set_locale(&self, locale: Locale) -> Result<()> {
        let live = self.running.lock();
        let running = live.as_ref().context("宿主已停止")?;
        let state = &running.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        ensure!(!self.locale_overridden(), "语言已由启动配置指定");
        if self.locale() == locale {
            return Ok(());
        }
        let value = serde_json::Value::String(locale.key().into());
        state
            .db
            .lock()
            .set_config(KEY, &value, now_ms())
            .map_err(|_| {
                state.journal.record(Event::LocaleFailed);
                anyhow::anyhow!("未能保存语言，请检查资料目录")
            })?;
        *self.appearance.locale.lock() = locale;
        state.journal.record(Event::LocaleChanged);
        let (reply, _) = async_channel::bounded(1);
        let _ = running.commands.try_send(super::plugins::Command::Manage(
            crate::PluginAction::Refresh,
            reply,
        ));
        Ok(())
    }
}
