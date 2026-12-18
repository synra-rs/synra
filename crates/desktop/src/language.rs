//! Language is scoped to the GPUI application, never a process-wide setting.
//! Only trusted native labels are translated. Guest and peer strings stay intact.
use anyhow::Result;
use gpui::{App, Context, Global, Task};
use synra_host::{Language, Locale, StartupPreferences};

use crate::{Source, workspace::Workspace};

/// Each branch is a checked Rust format string. Only the selected branch
/// evaluates its arguments, and dynamic text is never used as a lookup key.
macro_rules! localized {
    ($lang:expr, $zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $lang {
            synra_host::Language::Chinese => format!($zh $(, $arg)*),
            synra_host::Language::English => format!($en $(, $arg)*),
        }
    };
}
pub(crate) use localized;

pub(crate) struct Startup(pub StartupPreferences);
impl Global for Startup {}

pub(crate) struct Current(pub Language);
impl Global for Current {}

pub(crate) fn language(cx: &App) -> Language {
    cx.try_global::<Current>()
        .map(|current| current.0)
        .unwrap_or_default()
}

pub(crate) fn startup() -> Result<Startup> {
    let locale = std::env::var_os("SYNRA_LOCALE")
        .map(|value| {
            value
                .to_str()
                .and_then(Locale::parse)
                .ok_or_else(|| anyhow::anyhow!("SYNRA_LOCALE must be system, zh-CN or en"))
        })
        .transpose()?;
    let theme = std::env::var_os("SYNRA_THEME")
        .map(|value| {
            value
                .to_str()
                .and_then(synra_host::Theme::parse)
                .ok_or_else(|| anyhow::anyhow!("SYNRA_THEME must be system, light or dark"))
        })
        .transpose()?;
    #[cfg(windows)]
    if crate::smoke_lifecycle() {
        return Ok(Startup(StartupPreferences::default()));
    }
    let system_language = Language::detect(sys_locale::get_locales());
    Ok(Startup(StartupPreferences {
        system_language,
        locale,
        theme,
        ..Default::default()
    }))
}

#[derive(Default)]
pub(crate) struct LanguageState {
    pub saving: Option<Task<()>>,
    pub failed: bool,
}

pub(crate) fn search_label(lang: Language) -> &'static str {
    lang.text(
        "搜索名称、平台或设备 ID",
        "Search by name, platform or device ID",
    )
}

impl Workspace {
    pub(crate) fn refresh_language(&self, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(host) = slot.get() else { return };
        let next = host.language();
        if language(cx) != next {
            cx.set_global(Current(next));
            self.field
                .update(cx, |field, cx| field.set_label(search_label(next), cx));
            self.installed.relabel(next, cx);
            if let Some(editor) = &self.settings.editor {
                editor.field.update(cx, |field, cx| {
                    field.set_label(next.text("本机名称", "Device name"), cx)
                });
            }
            if let Some(log) = &self.settings.diagnostics {
                log.update(cx, |panel, cx| panel.relabel(next, cx));
            }
            cx.refresh_windows();
        }
    }

    pub(crate) fn choose_locale(&mut self, mode: Locale, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(host) = slot.get() else { return };
        if host.locale_overridden() || host.locale() == mode || self.language.saving.is_some() {
            return;
        }
        self.language.failed = false;
        let slot = slot.clone();
        let save = cx
            .background_executor()
            .spawn(async move { slot.get().is_some_and(|host| host.set_locale(mode).is_ok()) });
        self.language.saving = Some(cx.spawn(async move |weak, cx| {
            let saved = save.await;
            let _ = weak.update(cx, |this, cx| {
                this.language.saving = None;
                this.language.failed = !saved;
                this.refresh_language(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }
}
