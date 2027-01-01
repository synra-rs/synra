//! Editing state stays on the foreground thread for exactly one page.
use gpui::{App, Entity, Focusable, Window};
use std::collections::HashMap;
use synra_host::{
    PluginPage,
    view::{Component, View},
};
use synra_ui::TextField;

#[cfg(all(test, feature = "smoke"))]
mod tests;

#[derive(Default)]
pub(crate) struct Editors(HashMap<u32, (Component, Entity<TextField>)>);

impl Editors {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn get(&self, node: u32) -> Option<&Entity<TextField>> {
        self.0.get(&node).map(|(_, field)| field)
    }

    pub(crate) fn focused(&self, window: &Window, cx: &App) -> bool {
        self.0
            .values()
            .any(|(_, field)| field.focus_handle(cx).is_focused(window))
    }

    pub(crate) fn composing(&self, window: &Window, cx: &App) -> bool {
        self.0.values().any(|(_, field)| {
            field.focus_handle(cx).is_focused(window) && field.read(cx).composing()
        })
    }

    /// A passive refresh retains selection, composition and undo only while the exact
    /// control is present. A changed binding cannot inherit a previous field's draft.
    pub(crate) fn reconcile(&mut self, page: Option<&PluginPage>, cx: &mut App) {
        let Some(view) = page.and_then(PluginPage::session).and_then(|s| s.view()) else {
            self.clear();
            return;
        };
        self.reconcile_view(view, cx);
    }

    fn reconcile_view(&mut self, view: &View, cx: &mut App) {
        self.0
            .retain(|id, (old, _)| view.component(*id) == Some(old));
        for (id, control) in view.editors() {
            if let Component::EditText {
                label, max_bytes, ..
            } = control
            {
                self.0.entry(id).or_insert_with(|| {
                    use gpui::AppContext;
                    let field =
                        cx.new(|cx| TextField::entry(label.clone(), *max_bytes as usize, cx));
                    (control.clone(), field)
                });
            }
        }
    }
}
