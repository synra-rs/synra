//! Application-level fixture exercising a stateful guest independently of its device actions.
use std::cell::Cell;
use synra_plugin_sdk::views::{
    Guest, Interaction, ViewContext, ViewEffect, ViewError, ViewNode, ViewTree,
};

thread_local! {
    static STATE: Cell<Option<(u64, u32)>> = const { Cell::new(None) };
}

fn count(id: u64) -> Result<u32, ViewError> {
    STATE
        .get()
        .filter(|(active, _)| *active == id)
        .map(|(_, n)| n)
        .ok_or(ViewError::Stale)
}

impl Guest for super::Guest {
    fn open(context: ViewContext) -> Result<ViewTree, ViewError> {
        if context.entry != "counter" || STATE.get().is_some() {
            return Err(ViewError::Unavailable);
        }
        STATE.set(Some((context.id, 0)));
        Self::read(context.id)
    }

    fn read(id: u64) -> Result<ViewTree, ViewError> {
        let n = count(id)?;
        Ok(ViewTree {
            root: 1,
            nodes: vec![
                ViewNode::column(1, [2, 3, 4]),
                ViewNode::text(2, "组件计数器"),
                ViewNode::status(3, format!("已点击 {n} 次")),
                ViewNode::button(4, "增加一次", "increment", true),
            ],
        })
    }

    fn interact(event: Interaction) -> Result<ViewEffect, ViewError> {
        if event.node != 4 || event.binding != "increment" || event.request == 0 {
            return Err(ViewError::Rejected);
        }
        STATE.set(Some((event.id, count(event.id)?.saturating_add(1))));
        Ok(ViewEffect::Refresh)
    }

    fn close(id: u64) {
        if count(id).is_ok() {
            STATE.set(None);
        }
    }
}
