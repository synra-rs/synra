//! A profile preference owned by the host, independent of grants and guest state.
use super::{Manager, PluginKey, State};
use anyhow::{Result, ensure};
use std::collections::BTreeSet;
use synra_store::{SynraDb, sqlite::now_ms};

const KEY: &str = "ui.favoritePlugins";

#[derive(Default)]
pub(super) struct Favorites(BTreeSet<String>);

impl Favorites {
    pub fn load(db: &SynraDb) -> Result<Self> {
        // An unreadable preference value must not hide the plugin management page.
        let ids = db
            .config()?
            .into_iter()
            .find(|row| row.key == KEY)
            .and_then(|row| serde_json::from_str(&row.value).ok())
            .unwrap_or_default();
        Ok(Self(ids))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains(id)
    }

    pub fn set(mut self, db: &SynraDb, id: &str, selected: bool) -> Result<()> {
        let changed = if selected {
            self.0.insert(id.to_owned())
        } else {
            self.0.remove(id)
        };
        if changed {
            if self.0.is_empty() {
                db.unset_config(KEY)?;
            } else {
                db.set_config(KEY, &serde_json::to_value(self.0)?, now_ms())?;
            }
        }
        Ok(())
    }
}

impl Manager {
    pub(super) fn favorite(&self, state: &State, key: PluginKey, selected: bool) -> Result<()> {
        let library = state.library.lock().clone();
        ensure!(
            library.ready
                && library
                    .installed
                    .iter()
                    .any(|card| { card.key == key && card.has_view }),
            "插件页面已变化，请重新选择"
        );
        let (id, _, _) = self.current(key)?;
        Favorites::load(&self.db)?.set(&self.db, id.as_str(), selected)
    }
}
