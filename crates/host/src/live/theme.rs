//! Profile preference and the effective appearance seen by the native UI and Wasm.
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use synra_store::{SynraDb, sqlite::now_ms};

use super::{Event, Host};

const KEY: &str = "ui.theme";

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

impl Theme {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

pub(super) struct Appearance {
    mode: Mutex<Theme>,
    overridden: bool,
    system_dark: AtomicBool,
}

impl Appearance {
    pub(super) fn load(db: &SynraDb, system_dark: bool, forced: Option<Theme>) -> Result<Self> {
        let mode = match forced {
            Some(theme) => theme,
            None => db
                .config()?
                .into_iter()
                .find(|row| row.key == KEY)
                .and_then(|row| serde_json::from_str::<String>(&row.value).ok())
                .and_then(|value| Theme::parse(&value))
                .unwrap_or_default(),
        };
        Ok(Self {
            mode: Mutex::new(mode),
            overridden: forced.is_some(),
            system_dark: AtomicBool::new(system_dark),
        })
    }

    pub(super) fn dark(&self) -> bool {
        self.mode
            .lock()
            .dark(self.system_dark.load(Ordering::Relaxed))
    }
}

impl Host {
    pub fn theme(&self) -> Theme {
        *self.appearance.mode.lock()
    }

    pub fn theme_overridden(&self) -> bool {
        self.appearance.overridden
    }

    /// System changes are transient and never write the profile.
    pub fn system_appearance(&self, dark: bool) -> bool {
        self.appearance.system_dark.store(dark, Ordering::Relaxed);
        self.appearance.dark()
    }

    /// Called on a background worker. Publish only after persistence succeeds.
    pub fn set_theme(&self, theme: Theme) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        ensure!(!self.theme_overridden(), "主题已由启动配置指定");
        if self.theme() == theme {
            return Ok(());
        }
        let value = serde_json::Value::String(theme.as_str().into());
        state
            .db
            .lock()
            .set_config(KEY, &value, now_ms())
            .map_err(|_| {
                state.journal.record(Event::ThemeFailed);
                anyhow::anyhow!("未能保存主题，请检查资料目录")
            })?;
        *self.appearance.mode.lock() = theme;
        state.journal.record(Event::ThemeChanged);
        Ok(())
    }
}
