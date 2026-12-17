//! Keep each node tied to the device list that produced it.
use crate::status;
use std::cell::RefCell;
use synra_plugin_sdk::host;
use synra_plugin_sdk::views::{Interaction, ViewEffect, ViewError, ViewNode};

thread_local! {
    static TARGETS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn append(nodes: &mut Vec<ViewNode>) {
    let mut targets = Vec::new();
    for peer in host::device_list()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.online)
        .take(8)
    {
        let base = 5 + targets.len() as u32 * 5;
        nodes.push(ViewNode::text(base, peer.name));
        nodes.push(ViewNode::select_file(base + 1, peer.id.clone(), "attach"));
        nodes.push(ViewNode::button(
            base + 2,
            "检查对端插件",
            "checkPeer",
            true,
        ));
        if let Some(label) = status::label(&peer.id) {
            nodes.push(ViewNode::status(base + 3, label));
        }
        if status::missing(&peer.id).is_some() {
            nodes.push(ViewNode::button(base + 4, "同步插件…", "syncPeer", true));
        }
        targets.push(peer.id);
    }
    TARGETS.set(targets);
}

pub(super) fn activate(event: Interaction) -> Result<ViewEffect, ViewError> {
    let offset = if event.binding == "checkPeer" { 7 } else { 9 };
    let n = event
        .node
        .checked_sub(offset)
        .filter(|n| n % 5 == 0)
        .ok_or(ViewError::Rejected)?;
    let target = TARGETS
        .with_borrow(|peers| peers.get((n / 5) as usize).cloned())
        .ok_or(ViewError::Stale)?;
    if event.binding == "checkPeer" {
        status::start(&target, None).map_err(|_| ViewError::Unavailable)?;
        return Ok(ViewEffect::Refresh);
    }
    let ticket = status::missing(&target).ok_or(ViewError::Stale)?;
    status::clear();
    Ok(ViewEffect::request_sync(ticket))
}

pub(super) fn close() {
    TARGETS.set(Vec::new());
    status::clear();
}
