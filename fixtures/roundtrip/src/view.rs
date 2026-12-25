//! Application-level fixture exercising a stateful guest independently of its device actions.
use std::cell::{Cell, RefCell};
use synra_plugin_sdk::views::{
    Guest, Interaction, ViewContext, ViewEffect, ViewError, ViewNode, ViewTree,
};
use synra_plugin_sdk::{Outcome, host};
mod peer;

thread_local! {
    static STATE: Cell<Option<(u64, u32)>> = const { Cell::new(None) };
    static NAVIGATION: Cell<Option<bool>> = const { Cell::new(None) };
    static TRAP: Cell<bool> = const { Cell::new(false) };
    static TRANSFER: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(super) fn check_event_fault() {
    if TRAP.get() {
        core::arch::wasm32::unreachable();
    }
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
        if !matches!(context.entry.as_str(), "counter" | "trap" | "navigation")
            || STATE.get().is_some()
        {
            return Err(ViewError::Unavailable);
        }
        NAVIGATION.set((context.entry == "navigation").then_some(false));
        TRAP.set(context.entry == "trap");
        STATE.set(Some((context.id, 0)));
        Self::read(context.id)
    }

    fn read(id: u64) -> Result<ViewTree, ViewError> {
        let n = count(id)?;
        let mut nodes = vec![
            ViewNode::text(2, "组件计数器"),
            ViewNode::status(3, format!("已点击 {n} 次")),
            ViewNode::button(4, "增加一次", "increment", true),
        ];
        match NAVIGATION.get() {
            Some(false) => nodes.push(ViewNode::header_action(60, "Files", "increment", true)),
            Some(true) => {
                nodes = vec![
                    ViewNode::back(61, "Back", "increment"),
                    ViewNode::text(62, "Example"),
                ];
            }
            None => {}
        }
        peer::append(&mut nodes);
        if let Some(status) = transfer_status() {
            nodes.push(ViewNode::status(50, status));
        }
        nodes.push(ViewNode::column(
            1,
            nodes.iter().map(|node| node.id).collect::<Vec<_>>(),
        ));
        Ok(ViewTree { root: 1, nodes })
    }

    fn interact(event: Interaction) -> Result<ViewEffect, ViewError> {
        let n = count(event.id)?;
        check_event_fault();
        if matches!(event.binding.as_str(), "checkPeer" | "syncPeer") {
            return peer::activate(event);
        }
        if event.binding == "attach" {
            let synra_plugin_sdk::views::ViewInput::Attachment(handle) = event.input else {
                return Err(ViewError::Rejected);
            };
            let Outcome::Ok(id) = host::transfer_send(&handle) else {
                return Err(ViewError::Rejected);
            };
            TRANSFER.replace(Some(id));
            return Ok(ViewEffect::Refresh);
        }
        if let Some(nested) = NAVIGATION.get()
            && event.node == if nested { 61 } else { 60 }
            && event.binding == "increment"
            && matches!(event.input, synra_plugin_sdk::views::ViewInput::Press)
        {
            NAVIGATION.set(Some(!nested));
            return Ok(ViewEffect::Refresh);
        }
        if event.node != 4
            || event.binding != "increment"
            || event.request == 0
            || !matches!(event.input, synra_plugin_sdk::views::ViewInput::Press)
        {
            return Err(ViewError::Rejected);
        }
        STATE.set(Some((event.id, n.saturating_add(1))));
        Ok(ViewEffect::Refresh)
    }

    fn close(id: u64) {
        if count(id).is_ok() {
            STATE.set(None);
            TRAP.set(false);
            TRANSFER.replace(None);
            peer::close();
        }
    }
}

fn transfer_status() -> Option<String> {
    TRANSFER.with_borrow(|id| {
        let Outcome::Ok(json) = host::transfer_status(id.as_deref()?) else {
            return Some("已提交，进度不可用".into());
        };
        let value: serde_json::Value = serde_json::from_str(&json).ok()?;
        let label = match value["state"].as_str()? {
            "completed" => "已送达",
            "failed" => "发送失败",
            "unconfirmed" => "未确认送达，请与对方核对",
            "cancelled" => "已取消",
            _ => "等待接收或传输中",
        };
        Some(format!(
            "{label} · {} / {} 字节",
            value["acknowledged"], value["total"]
        ))
    })
}
