//! Local search over the installed catalog. Selection is an ID, never a row number.
use synra_host::{PluginCard, PluginLibrary};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    #[default]
    All,
    Pending,
    Active,
}

struct Row {
    id: String,
    text: String,
    active: bool,
    approved: bool,
}

impl From<&PluginCard> for Row {
    fn from(card: &PluginCard) -> Self {
        Self {
            id: card.key.id.to_string(),
            text: format!(
                "{}\n{}\n{}\n{}",
                card.title,
                card.key.id,
                card.publisher,
                card.description.as_deref().unwrap_or_default()
            )
            .to_lowercase(),
            active: card.active,
            approved: card.approved,
        }
    }
}

#[derive(Default)]
pub(crate) struct Installed {
    rows: Vec<Row>,
    visible: Vec<usize>,
    selected: Option<String>,
    query: String,
    pub filter: Filter,
    initialized: bool,
}

impl Installed {
    pub fn refresh(&mut self, library: &PluginLibrary) {
        if library.ready {
            self.replace(library.installed.iter().map(Row::from).collect());
        }
    }

    fn replace(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.refilter(!self.initialized && self.selected.is_none());
        self.initialized = true;
    }

    fn refilter(&mut self, allow_first: bool) {
        self.visible.clear();
        self.visible
            .extend(self.rows.iter().enumerate().filter_map(|(i, row)| {
                let matches = match self.filter {
                    Filter::All => true,
                    Filter::Pending => !row.approved,
                    Filter::Active => row.active,
                };
                (matches && row.text.contains(&self.query)).then_some(i)
            }));
        if self.position().is_none() {
            // Only explicit filtering or first load may select the first match.
            self.selected = if allow_first {
                self.id_at(0).map(str::to_owned)
            } else {
                None
            };
        }
    }

    pub fn set(&mut self, query: &str, filter: Filter) -> bool {
        let query = query.trim().to_lowercase();
        if self.query == query && self.filter == filter {
            return false;
        }
        self.query = query;
        self.filter = filter;
        self.refilter(true);
        true
    }

    pub fn filtered(&self) -> bool {
        self.filter != Filter::All || !self.query.is_empty()
    }

    /// An explicit install/upgrade targets a package even before its snapshot arrives.
    pub fn reveal(&mut self, id: String) {
        self.set("", Filter::All);
        self.selected = Some(id);
    }

    pub fn matching<'a>(&'a self, query: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.rows
            .iter()
            .enumerate()
            .filter_map(move |(i, row)| row.text.contains(query).then_some(i))
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }

    fn id_at(&self, index: usize) -> Option<&str> {
        Some(self.rows[*self.visible.get(index)?].id.as_str())
    }

    pub fn at<'a>(&self, index: usize, library: &'a PluginLibrary) -> Option<&'a PluginCard> {
        let card = library.installed.get(*self.visible.get(index)?)?;
        (Some(card.key.id.as_str()) == self.id_at(index)).then_some(card)
    }

    pub fn selected(&self, id: &str) -> bool {
        self.selected.as_deref() == Some(id)
    }

    pub fn position(&self) -> Option<usize> {
        let id = self.selected.as_deref()?;
        self.visible.iter().position(|&i| self.rows[i].id == id)
    }

    pub fn current<'a>(&self, library: &'a PluginLibrary) -> Option<&'a PluginCard> {
        self.at(self.position()?, library)
    }

    pub fn select(&mut self, id: &str) -> bool {
        if !self.visible.iter().any(|&i| self.rows[i].id == id) {
            return false;
        }
        self.selected = Some(id.to_owned());
        true
    }

    pub fn step(&mut self, forward: bool) {
        let count = self.len();
        if count == 0 {
            return;
        }
        let next = match (self.position(), forward) {
            (Some(i), true) => (i + 1) % count,
            (Some(i), false) => (i + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        self.selected = self.id_at(next).map(str::to_owned);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, active: bool) -> Row {
        Row {
            id: id.into(),
            text: format!("notes\n{id}\n跨设备笔记"),
            active,
            approved: active,
        }
    }

    #[test]
    fn explicit_queries_compose_with_status_and_arrows_wrap() {
        let mut list = Installed::default();
        list.replace(vec![row("alpha", false), row("bravo", true)]);
        list.set("  BRAvO ", Filter::All);
        assert!(list.selected("bravo"));
        list.set("notes", Filter::Pending);
        assert!(list.selected("alpha"));
        list.set("笔记", Filter::Active);
        assert!(list.selected("bravo"));
        list.set("missing", Filter::All);
        list.step(true);
        assert_eq!(list.len(), 0);
        assert_eq!(list.position(), None);
        list.set("", Filter::All);
        list.step(false);
        assert!(list.selected("bravo"));
        list.step(true);
        assert!(list.selected("alpha"));
    }

    #[test]
    fn removing_or_filtering_out_a_live_target_never_selects_its_neighbor() {
        let mut list = Installed::default();
        list.replace(vec![row("a", true), row("b", true)]);
        list.select("b");
        list.replace(vec![row("b", true), row("c", true)]);
        assert_eq!(list.position(), Some(0));
        list.set("", Filter::Active);
        list.replace(vec![row("b", false), row("c", true)]);
        assert_eq!(list.position(), None);
        assert!(!list.select("b"));
        list.step(false);
        list.replace(vec![row("d", true)]);
        assert_eq!(list.position(), None);
        list.replace(vec![row("c", true), row("d", true)]);
        assert_eq!(list.position(), None);
        list.reveal("new".into());
        list.replace(vec![row("d", true), row("new", false)]);
        assert!(list.selected("new") && !list.filtered());
    }
}
