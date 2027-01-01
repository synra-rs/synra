//! Live, profile-scoped diagnostics. The list subscribes only while open.
#[cfg(all(windows, feature = "smoke"))]
pub(crate) mod check;
mod export;
pub(crate) mod metadata;
mod rows;
mod view;

use std::time::Duration;

use gpui::{App, Context, Entity, ListAlignment, ListState, Subscription, Task, prelude::*, px};
use synra_host::diagnostics::{Journal, Level};
use synra_ui::{QueryChanged, TextField};

use rows::Rows;

pub(crate) struct Diagnostics {
    journal: Journal,
    coalesced: u64,
    rows: Rows,
    list: ListState,
    pub search: Entity<TextField>,
    _filter: Subscription,
    refresh: Option<Task<()>>,
    #[cfg(all(windows, feature = "smoke"))]
    built: Option<Vec<usize>>,
    paused: bool,
    following: bool,
    expanded: Option<u64>,
    lost_anchor: bool,
    pub(crate) feedback: Option<Result<&'static str, &'static str>>,
    export: Option<Task<()>>,
}

impl Diagnostics {
    pub fn new(journal: Journal, cx: &mut Context<Self>) -> Self {
        let lang = crate::language::language(cx);
        let search = cx.new(|cx| {
            TextField::search(lang.text("搜索事件或说明", "Search events and details"), cx)
        });
        let filter = cx.subscribe(&search, |this, _, event: &QueryChanged, cx| {
            this.rows.query = event.0.trim().to_owned();
            this.refilter(this.rows.level, cx);
        });
        let list = ListState::new(0, ListAlignment::Top, px(120.));
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |event, _, cx| {
            if event.visible_range.end < event.count || event.is_scrolled {
                let _ = weak.update(cx, |this, cx| {
                    if this.following {
                        this.following = false;
                        cx.notify();
                    }
                });
            }
        });
        let mut panel = Self {
            journal,
            coalesced: 0,
            rows: Rows::new(lang),
            list,
            search,
            _filter: filter,
            refresh: None,
            #[cfg(all(windows, feature = "smoke"))]
            built: None,
            paused: false,
            following: true,
            expanded: None,
            lost_anchor: false,
            feedback: None,
            export: None,
        };
        panel.set_visible(true, cx);
        panel
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if !visible || self.paused {
            self.refresh = None;
            return;
        }
        if self.refresh.is_some() {
            return;
        }
        let changes = self.journal.subscribe();
        let refresh = cx.spawn(async move |weak, cx| {
            while changes.recv().await.is_ok() {
                // Under load, batch UI work. The producer only replaces a wakeup.
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                if weak.update(cx, |this, cx| this.sync(cx)).is_err() {
                    break;
                }
            }
        });
        self.refresh = Some(refresh);
        self.sync(cx);
    }

    pub fn composing(&self, cx: &App) -> bool {
        self.search.read(cx).composing()
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if self.paused || self.refresh.is_none() {
            return;
        }
        let updates = self.journal.after(self.rows.cursor());
        let coalesced = self.journal.coalesced_snapshots();
        let changed = self.coalesced != coalesced;
        self.coalesced = coalesced;
        if updates.is_empty() {
            if changed {
                cx.notify();
            }
            return;
        }
        let top = self.list.logical_scroll_top();
        let reading = self.rows.visible.get(top.item_ix).map(|e| e.id);
        let delta = self.rows.append(updates);
        if delta.removed > 0 {
            self.list.splice(0..delta.removed, 0);
            if self.expanded.is_some_and(|id| id <= self.rows.dropped()) {
                self.expanded = None;
            }
        }
        let end = self.list.item_count();
        if delta.added > 0 {
            self.list.splice(end..end, delta.added);
        }
        if self.following {
            self.list.scroll_to_end();
        } else if let Some(id) = reading
            && id <= self.rows.dropped()
        {
            self.lost_anchor = true;
            self.list.scroll_to(Default::default());
        }
        // ListState::splice preserves the surviving anchor's offset in the row.
        cx.notify();
    }

    // A save can finish while the user is opening diagnostics. Rebuild the
    // filter in the display language without resetting the query or focus.
    pub(crate) fn relabel(&mut self, lang: synra_host::Language, cx: &mut Context<Self>) {
        self.rows.language = lang;
        self.search.update(cx, |field, cx| {
            field.set_label(lang.text("搜索事件或说明", "Search events and details"), cx)
        });
        self.refilter(self.rows.level, cx);
    }

    fn refilter(&mut self, level: Option<Level>, cx: &mut Context<Self>) {
        self.rows.filter(level);
        self.expanded = None;
        self.lost_anchor = false;
        self.feedback = None;
        self.list
            .splice(0..self.list.item_count(), self.rows.visible.len());
        if self.following {
            self.list.scroll_to_end();
        } else {
            self.list.scroll_to(Default::default());
        }
        cx.notify();
    }

    fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        self.set_visible(true, cx);
        cx.notify();
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        self.following = true;
        self.lost_anchor = false;
        self.list.scroll_to_end();
        cx.notify();
    }

    fn expand(&mut self, id: u64, cx: &mut Context<Self>) {
        self.following = false;
        let previous = self.expanded;
        self.expanded = (previous != Some(id)).then_some(id);
        for target in [previous, self.expanded].into_iter().flatten() {
            if let Ok(index) = self
                .rows
                .visible
                .binary_search_by_key(&target, |entry| entry.id)
            {
                self.list.remeasure_items(index..index + 1);
            }
        }
        cx.notify();
    }
}
