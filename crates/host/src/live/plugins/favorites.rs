//! One home destination per plugin. SQLite catalog order stays intact for
//! binary lookups. Only the home projection applies the user's ordering.
use super::{Manager, PluginCard, PluginKey, PluginLibrary, State};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use synra_store::{SynraDb, sqlite::now_ms};

#[cfg(test)]
mod tests;

const KEY: &str = "ui.homeActions";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Favorites {
    pinned: Vec<String>,
    hidden: Vec<String>,
    order: Vec<String>,
}

fn identity(card: &PluginCard) -> String {
    let id = card.key.id.as_str();
    card.navigation
        .home
        .as_ref()
        .map_or_else(|| id.to_owned(), |entry| format!("{id}:{}", entry.id))
}

impl Favorites {
    pub fn load(db: &SynraDb) -> Result<Self> {
        Ok(db
            .config()?
            .into_iter()
            .find(|row| row.key == KEY)
            .map(|row| serde_json::from_str(&row.value))
            .transpose()?
            .unwrap_or_default())
    }

    fn save(&self, db: &SynraDb) -> Result<()> {
        if self.pinned.is_empty() && self.hidden.is_empty() && self.order.is_empty() {
            db.unset_config(KEY)?;
        } else {
            db.set_config(KEY, &serde_json::to_value(self)?, now_ms())?;
        }
        Ok(())
    }

    pub fn apply(&self, cards: &mut [PluginCard]) {
        let mut visible = Vec::new();
        for (index, card) in cards.iter_mut().enumerate() {
            let key = identity(card);
            let pinned = self.pinned.contains(&key);
            card.favorite = card.has_view
                && !self.hidden.contains(&key)
                && (pinned || (card.active && card.navigation.default_visible));
            card.navigation.position = None;
            if card.favorite {
                let rank = self
                    .order
                    .iter()
                    .position(|item| item == &key)
                    .unwrap_or(usize::MAX);
                visible.push((rank, index));
            }
        }
        visible.sort_unstable();
        for (pos, (_, index)) in visible.into_iter().enumerate() {
            cards[index].navigation.position = Some(pos as u32);
        }
    }

    fn clear(&mut self, id: &str) {
        for list in [&mut self.pinned, &mut self.hidden, &mut self.order] {
            list.retain(|item| item.split(':').next() != Some(id));
        }
    }

    pub fn forget(mut self, db: &SynraDb, id: &str) -> Result<()> {
        self.clear(id);
        self.save(db)
    }

    fn set(&mut self, cards: &[PluginCard], card: &PluginCard, selected: bool) {
        if selected == card.favorite {
            return;
        }
        self.clear(card.key.id.as_str());
        let key = identity(card);
        if selected {
            for visible in cards.iter().filter(|p| p.favorite) {
                let id = identity(visible);
                if !self.order.contains(&id) {
                    self.order.push(id);
                }
            }
            self.pinned.push(key.clone());
            self.order.push(key);
        } else if card.navigation.home.is_some() {
            self.hidden.push(key);
        }
    }

    fn reorder(&mut self, cards: &[PluginCard], key: &PluginKey, earlier: bool) -> Result<()> {
        let mut entries: Vec<_> = cards.iter().filter(|p| p.favorite).collect();
        entries.sort_by_key(|p| p.navigation.position);
        let i = entries
            .iter()
            .position(|p| p.key == *key)
            .context("快捷入口已变化")?;
        let j = if earlier {
            i.checked_sub(1)
        } else {
            i.checked_add(1)
        };
        let next = j.filter(|n| *n < entries.len()).context("已到列表边界")?;
        let mut order: Vec<_> = entries.into_iter().map(identity).collect();
        order.swap(i, next);
        // Retain the relative positions of temporarily unavailable shortcuts.
        let mut sorted = order.iter();
        for old in &mut self.order {
            if order.contains(old)
                && let Some(replacement) = sorted.next()
            {
                old.clone_from(replacement);
            }
        }
        self.order.extend(sorted.cloned());
        Ok(())
    }
}

impl Manager {
    fn favorite_catalog(
        &self,
        state: &State,
        key: &PluginKey,
    ) -> Result<std::sync::Arc<PluginLibrary>> {
        let library = state.library.lock().clone();
        ensure!(
            library.ready
                && library
                    .installed
                    .iter()
                    .any(|card| card.key == *key && card.has_view),
            "插件页面已变化，请重新选择"
        );
        self.current(key.clone())?;
        Ok(library)
    }

    pub(super) fn favorite(&self, state: &State, key: PluginKey, selected: bool) -> Result<()> {
        let lib = self.favorite_catalog(state, &key)?;
        let card = lib.find_by_id(key.id.as_str()).context("插件页面已变化")?;
        let mut prefs = Favorites::load(&self.db)?;
        prefs.set(&lib.installed, card, selected);
        prefs.save(&self.db)
    }

    pub(super) fn move_favorite(&self, state: &State, key: PluginKey, earlier: bool) -> Result<()> {
        let lib = self.favorite_catalog(state, &key)?;
        let mut prefs = Favorites::load(&self.db)?;
        prefs.reorder(&lib.installed, &key, earlier)?;
        prefs.save(&self.db)
    }
}
