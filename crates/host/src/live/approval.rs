//! Granted actions run outside Wasm. Selection defaults to local review.
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use synra_core::plugin_events::ActionApproval;
use synra_plugin_host::CallError;
use synra_protocol::{DeviceId, PluginId, RequestId};

use super::{Host, Network, State, plugins::PluginKey};

mod automatic;
pub(super) use automatic::{Granted, run};
mod catalog;
pub use catalog::{AppName, MAX_APPLICATIONS};
mod content;
pub(super) use content::clipboard_text;
mod decision;
mod files;
#[cfg(windows)]
mod foreground;
#[cfg(windows)]
mod fresh;
#[cfg(windows)]
mod keyboard;
mod native;
mod preview;
#[cfg(windows)]
mod selection;
use crate::ReviewAction;

type Handler = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Metadata may appear in a snapshot. Text stays off the activity stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionPrompt {
    pub id: RequestId,
    pub expires: Instant,
    pub action: ReviewAction,
    pub peer: DeviceId,
    pub device: String,
    pub plugin: PluginKey,
}

#[derive(Clone)]
pub struct ActionReview {
    pub prompt: ActionPrompt,
    pub text: Arc<str>,
    pub origin: Option<Arc<str>>,
}

enum Effect {
    Paste(Box<dyn FnOnce(&str) -> synra_core::plugin_events::ActionOutcome + Send>),
    Apply(Box<dyn FnOnce(&str) -> bool + Send>),
    #[cfg_attr(
        not(any(windows, test, feature = "test-peer")),
        expect(
            dead_code,
            reason = "only Windows and test profiles register action providers"
        )
    )]
    Preview(Box<dyn FnOnce() -> Option<String> + Send>),
    Share,
}

struct Incoming {
    effect: Effect,
    application: Option<catalog::Application>,
    approval: ActionApproval,
    review: ActionReview,
}

#[derive(Default)]
struct Slot {
    pending: Option<Incoming>,
    reading: Option<ActionPrompt>,
    next: Option<Instant>,
}

pub(super) struct Desk {
    slot: Mutex<Slot>,
    catalog: Mutex<catalog::Catalog>,
    file_source: Mutex<Option<files::Source>>,
    handlers: Mutex<native::Handlers>,
}

impl Desk {
    pub(super) fn new(network: Network, rows: &[synra_store::ConfigRow]) -> Self {
        Self {
            slot: Mutex::default(),
            catalog: Mutex::new(catalog::Catalog::load(rows)),
            file_source: Mutex::new(files::source(network)),
            handlers: Mutex::new(native::Handlers::new(network)),
        }
    }

    pub(super) fn names(&self) -> Arc<[AppName]> {
        self.catalog.lock().names.clone()
    }

    pub(super) fn append_applications(&self, output: &mut Vec<String>) {
        output.extend(self.catalog.lock().labels());
    }

    pub(super) fn available(&self, action: ReviewAction) -> bool {
        self.handlers.lock().get(action).is_some()
    }

    pub(super) fn prompt(&self) -> Option<ActionPrompt> {
        let slot = self.slot.lock();
        slot.pending
            .as_ref()
            .map(|entry| entry.review.prompt.clone())
            .or_else(|| slot.reading.clone())
    }

    pub(super) fn discard_if(&self, predicate: impl FnOnce(&ActionPrompt) -> bool) {
        let mut slot = self.slot.lock();
        if let Some(prompt) = &slot.reading {
            if predicate(prompt) {
                slot.reading = None;
            }
            return;
        }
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
        Some(slot.pending.as_ref()?.review.prompt.expires)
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
            let _ = pending.approval.resolve(false, |_| false);
        }
        true
    }
}

impl State {
    pub(super) fn request_approval(
        &self,
        plugin: &PluginId,
        action: ReviewAction,
        text: &str,
    ) -> Result<String, CallError> {
        let denied = || CallError::new(CallError::CAPABILITY_DENIED, "action approval unavailable");
        if !self.approval.available(action) {
            return Err(denied());
        }
        let approval = self
            .events
            .prepare_action(plugin, action)
            .map_err(|_| denied())?;
        if action == ReviewAction::WriteClipboard
            && let Some(written) =
                self.write_clipboard_response(plugin, approval.peer(), approval.revision(), text)
        {
            return written.then(|| "null".to_owned()).ok_or_else(denied);
        }
        if matches!(
            action,
            ReviewAction::WriteClipboard | ReviewAction::OpenUrl | ReviewAction::SimulateKeys
        ) || (action == ReviewAction::ReadSelection
            && self.direct_selection(plugin, approval.revision()))
        {
            return self.queue_granted(plugin, approval, action, text);
        }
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
        let prompt = ActionPrompt {
            id,
            expires: Instant::now() + approval.remaining(),
            action,
            peer,
            device: device.display_name,
            plugin: PluginKey {
                id: plugin.clone(),
                revision: approval.revision(),
            },
        };
        let mut slot = self.approval.slot.lock();
        let invalid = || CallError::new(CallError::BAD_ARGUMENT, "invalid action content");
        let (text, mut origin, application) = if action == ReviewAction::OpenApplication {
            let app = self
                .approval
                .catalog
                .lock()
                .find(text)
                .ok_or_else(invalid)?;
            (
                Arc::from(app.path()),
                Some(Arc::from(app.name())),
                Some(app),
            )
        } else {
            let (value, origin) = content::validate(action, text).ok_or_else(invalid)?;
            (value, origin, None)
        };
        let now = Instant::now();
        if slot.pending.is_some()
            || slot.reading.is_some()
            || slot.next.is_some_and(|due| due > now)
        {
            return Err(CallError::new("busy", "action approval busy"));
        }
        let effect = self
            .approval
            .handlers
            .lock()
            .get(action)
            .and_then(|adapter| adapter.bind(&text, &mut origin))
            .ok_or_else(|| CallError::new("unavailable", "cannot bind action target"))?;
        slot.next = Some(now + Duration::from_secs(2));
        slot.pending = Some(Incoming {
            effect,
            application,
            approval,
            review: ActionReview {
                prompt,
                text,
                origin,
            },
        });
        drop(slot);
        self.signals.refresh();
        Ok(serde_json::json!({"approval":id}).to_string())
    }
}
