use super::*;
use crate::{HostConfig, Language, Locale, Network, Profile, StartupPreferences};
use std::time::Duration;

#[test]
fn supported_system_languages_respect_user_order() {
    assert_eq!(
        Language::detect(["fr-FR", "zh_Hans", "en"]),
        Language::Chinese
    );
    assert_eq!(Language::detect(["EN-us", "zh"]), Language::English);
    assert_eq!(Language::detect(["de"]), Language::English);
    assert_eq!(Language::detect(["zh_CN.UTF-8"]), Language::Chinese);
    assert_eq!(
        Locale::parse("zh-CN"),
        Some(Locale::Fixed(Language::Chinese))
    );
    assert_eq!(Locale::parse("en"), Some(Locale::Fixed(Language::English)));
    assert_eq!(Locale::parse("system"), Some(Locale::System));
    assert_eq!(Locale::parse("en-GB"), None);
}

#[test]
fn plugin_queries_follow_persisted_language_and_read_only_overrides() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let config = HostConfig {
        directory: dir.path().join("desktop"),
        network: Network::Loopback,
        display_name: None,
    };
    let path = config.directory.join(synra_store::DB_FILE_NAME);
    let mut profile = Profile::claim(config)?.unwrap();
    let wait = Duration::from_secs(5);
    let defaults = StartupPreferences {
        system_language: Language::English,
        ..Default::default()
    };
    let app = profile.start_with_preferences(defaults)?;
    let state = app.running.lock().as_ref().unwrap().state.clone();
    let guest = NativeAccess(Arc::downgrade(&state));
    assert_eq!(app.locale(), Locale::System);
    assert_eq!(guest.locale(), "en");
    let chinese = Locale::Fixed(Language::Chinese);
    let writable = std::mem::replace(&mut *state.db.lock(), SynraDb::open_read_only(&path)?);
    assert!(app.set_locale(chinese).is_err());
    assert_eq!(guest.locale(), "en");
    assert_eq!(app.locale(), Locale::System);
    *state.db.lock() = writable;
    drop(state);
    app.set_locale(chinese)?;
    assert_eq!(guest.locale(), "zh-CN");
    app.shutdown(wait)?;
    assert!(app.set_locale(Locale::System).is_err());

    let forced = profile.start_with_preferences(StartupPreferences {
        locale: Some(Locale::System),
        ..defaults
    })?;
    assert!(forced.locale_overridden());
    assert_eq!(forced.language(), Language::English);
    assert!(forced.set_locale(chinese).is_err());
    forced.shutdown(wait)?;
    let restored = profile.start_with_preferences(defaults)?;
    assert_eq!(restored.locale(), chinese);
    assert_eq!(restored.language(), Language::Chinese);
    restored.set_locale(Locale::System)?;
    assert_eq!(restored.language(), Language::English);
    restored.shutdown(wait)?;
    let changed = profile.start()?;
    assert_eq!(changed.locale(), Locale::System);
    assert_eq!(changed.language(), Language::Chinese);
    Ok(())
}
