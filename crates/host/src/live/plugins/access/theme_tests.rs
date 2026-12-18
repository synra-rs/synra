use super::*;
use crate::{HostConfig, Network, Profile, Theme};
use std::time::Duration;

fn local(dir: &tempfile::TempDir) -> HostConfig {
    HostConfig {
        directory: dir.path().join("desk"),
        display_name: None,
        network: Network::Loopback,
    }
}

#[test]
fn guest_follows_the_effective_theme_and_overrides_do_not_touch_storage() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut profile = Profile::claim(local(&dir))?.unwrap();
    let live = profile.start_with_preferences(crate::StartupPreferences {
        system_dark: false,
        theme: None,
        ..Default::default()
    })?;
    let guest = NativeAccess(Arc::downgrade(&live.running.lock().as_ref().unwrap().state));
    assert_eq!(live.theme(), Theme::Dark);
    assert!(guest.dark_mode());
    live.set_theme(Theme::System)?;
    assert!(!guest.dark_mode());
    assert!(live.system_appearance(true));
    assert!(guest.dark_mode());
    live.set_theme(Theme::Light)?;
    assert!(!live.system_appearance(true));
    assert!(!guest.dark_mode());
    live.shutdown(Duration::from_secs(5))?;
    assert!(live.set_theme(Theme::Dark).is_err());

    let forced = profile.start_with_preferences(crate::StartupPreferences {
        system_dark: true,
        theme: Some(Theme::Dark),
        ..Default::default()
    })?;
    assert!(forced.theme_overridden());
    assert!(forced.set_theme(Theme::Light).is_err());
    assert!(forced.system_appearance(false));
    forced.shutdown(Duration::from_secs(5))?;
    let restored = profile.start_with_preferences(crate::StartupPreferences {
        system_dark: true,
        theme: None,
        ..Default::default()
    })?;
    assert_eq!(restored.theme(), Theme::Light);
    restored.set_theme(Theme::System)?;
    restored.shutdown(Duration::from_secs(5))?;
    let system = profile.start_with_preferences(crate::StartupPreferences {
        system_dark: false,
        theme: None,
        ..Default::default()
    })?;
    assert_eq!(system.theme(), Theme::System);
    assert!(!system.appearance.dark());
    Ok(())
}

#[test]
fn failed_theme_write_preserves_colors_and_unrelated_preferences() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let config = local(&dir);
    let path = config.directory.join(synra_store::DB_FILE_NAME);
    let live = crate::Host::start(config)?;
    let state = live.running.lock().as_ref().unwrap().state.clone();
    state
        .db
        .lock()
        .set_config("ui.locale", &serde_json::json!("zh-CN"), 1)?;
    let read_only = SynraDb::open_read_only(&path)?;
    let writable = std::mem::replace(&mut *state.db.lock(), read_only);
    assert!(live.set_theme(Theme::Light).is_err());
    assert_eq!(live.theme(), Theme::Dark);
    *state.db.lock() = writable;
    live.set_theme(Theme::Light)?;
    assert!(
        state
            .db
            .lock()
            .config()?
            .iter()
            .any(|row| row.key == "ui.locale" && row.value == r#""zh-CN""#)
    );
    Ok(())
}
