//! One profile-local clipboard review. Only explicit review exposes the text.
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use synra_core::plugin_events::ClipboardApproval;
use synra_plugin_host::CallError;
use synra_protocol::{DeviceId, PluginId, RequestId};

use super::{Network, State, plugins::PluginKey};

mod decision;

type Writer = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Metadata may appear in a snapshot. Text stays off the activity stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardPrompt {
    pub id: RequestId,
    pub peer: DeviceId,
    pub device: String,
    pub plugin: PluginKey,
}

pub struct ClipboardReview {
    pub prompt: ClipboardPrompt,
    pub text: Arc<str>,
}

struct Incoming {
    approval: ClipboardApproval,
    review: ClipboardReview,
}

#[derive(Default)]
struct Slot {
    pending: Option<Incoming>,
    next: Option<Instant>,
}

pub(super) struct Desk {
    slot: Mutex<Slot>,
    writer: Mutex<Option<Writer>>,
}

impl Desk {
    pub(super) fn new(network: Network) -> Self {
        let writer = native_writer(network);
        Self {
            slot: Mutex::default(),
            writer: Mutex::new(writer),
        }
    }

    pub(super) fn available(&self) -> bool {
        self.writer.lock().is_some()
    }

    pub(super) fn prompt(&self) -> Option<ClipboardPrompt> {
        self.slot
            .lock()
            .pending
            .as_ref()
            .map(|entry| entry.review.prompt.clone())
    }

    pub(super) fn discard_if(&self, predicate: impl FnOnce(&ClipboardPrompt) -> bool) {
        let mut slot = self.slot.lock();
        if slot
            .pending
            .as_ref()
            .is_some_and(|p| predicate(&p.review.prompt))
        {
            slot.pending = None;
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        let slot = self.slot.lock();
        Some(Instant::now() + slot.pending.as_ref()?.approval.remaining())
    }

    pub(super) fn expire(&self) -> bool {
        let pending = {
            let mut slot = self.slot.lock();
            if slot
                .pending
                .as_ref()
                .is_none_or(|p| !p.approval.remaining().is_zero())
            {
                return false;
            }
            slot.pending.take()
        };
        if let Some(pending) = pending {
            let _ = pending.approval.resolve(false, || false);
        }
        true
    }
}

fn native_writer(network: Network) -> Option<Writer> {
    if network == Network::Loopback {
        return None;
    }
    #[cfg(windows)]
    return Some(Arc::new(|text| {
        clipboard_win::set_clipboard_string(text).is_ok()
    }));
    #[cfg(not(windows))]
    None
}

// One visible line. Reject hidden direction overrides, controls and ambiguous
// boundaries instead of displaying a different string from the one written.
fn reviewable(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 1024
        && text.trim() == text
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
}

impl State {
    pub(super) fn request_clipboard(
        &self,
        plugin: &PluginId,
        text: &str,
    ) -> Result<String, CallError> {
        let denied = || {
            CallError::new(
                CallError::CAPABILITY_DENIED,
                "clipboard approval unavailable",
            )
        };
        if !self.clipboard.available() {
            return Err(denied());
        }
        if !reviewable(text) {
            return Err(CallError::new(
                CallError::BAD_ARGUMENT,
                "expected short single-line text",
            ));
        }
        let approval = self
            .events
            .prepare_clipboard(plugin)
            .map_err(|_| denied())?;
        let peer = approval.peer();
        let device = self
            .db
            .lock()
            .paired_device(&peer.to_string())
            .ok()
            .flatten()
            .filter(|row| !row.blocked)
            .ok_or_else(denied)?;
        let id = approval.id();
        let prompt = ClipboardPrompt {
            id,
            peer,
            device: device.display_name,
            plugin: PluginKey {
                id: plugin.clone(),
                revision: approval.revision(),
            },
        };
        let mut slot = self.clipboard.slot.lock();
        let now = Instant::now();
        if slot.pending.is_some() || slot.next.is_some_and(|due| due > now) {
            return Err(CallError::new("busy", "clipboard approval busy"));
        }
        slot.next = Some(now + Duration::from_secs(2));
        slot.pending = Some(Incoming {
            approval,
            review: ClipboardReview {
                prompt,
                text: Arc::from(text),
            },
        });
        drop(slot);
        let _ = self.dirty.try_send(());
        Ok(serde_json::json!({"approval":id}).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_bounded_single_line_text_can_be_reviewed() {
        assert!(reviewable("hello 你好 ☃"));
        assert!(reviewable(&"a".repeat(1024)));
        for hidden in [
            "",
            " ",
            "a\tb",
            "a\0b",
            "a\nb",
            "a\u{202e}b",
            "a\u{200b}b",
            " tail",
            "tail ",
        ] {
            assert!(!reviewable(hidden));
        }
        assert!(!reviewable(&"中".repeat(342)));
        assert!(!Desk::new(Network::Loopback).available());
    }
}
