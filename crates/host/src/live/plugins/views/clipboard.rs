//! A foreground gesture can consume one clipboard operation or authorize one
//! response from the contacted peer. Hidden and reopened pages lose the grant.
use super::{PluginPage, input};
use crate::{DeviceId, ReviewAction, live::State};
use parking_lot::Mutex;
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};
use synra_plugin_host::host_calls::CallError;
use synra_protocol::PluginId;

struct Adapter {
    read: Box<dyn Fn() -> Option<String> + Send + Sync>,
    write: Box<dyn Fn(String) -> bool + Send + Sync>,
}

#[derive(Default)]
pub(super) struct Bridge {
    adapter: OnceLock<Adapter>,
    pending: Mutex<Option<Gesture>>,
}

impl PluginPage {
    #[cfg(windows)]
    pub fn attach_system_clipboard(&self) {
        self.attach_clipboard(
            || {
                use clipboard_win::{Clipboard, formats, raw};
                let _lock = Clipboard::new_attempts(5).ok()?;
                if raw::is_format_avail(formats::CF_HDROP)
                    || raw::size(formats::CF_UNICODETEXT)?.get() > 4096
                {
                    return None;
                }
                clipboard_win::get(formats::Unicode).ok()
            },
            |text| clipboard_win::set_clipboard_string(&text).is_ok(),
        );
    }

    pub fn attach_clipboard(
        &self,
        read: impl Fn() -> Option<String> + Send + Sync + 'static,
        write: impl Fn(String) -> bool + Send + Sync + 'static,
    ) -> bool {
        self.lease
            .clipboard
            .adapter
            .set(Adapter {
                read: Box::new(read),
                write: Box::new(write),
            })
            .is_ok()
    }
}

enum Gesture {
    Press,
    Awaiting {
        peer: DeviceId,
        generation: u64,
        start: Instant,
    },
}

impl Bridge {
    pub(super) fn begin(&self) {
        if self.adapter.get().is_some() {
            *self.pending.lock() = Some(Gesture::Press);
        }
    }
}

pub(in crate::live::plugins) fn sent(id: &PluginId, target: DeviceId) {
    input::with_press(id, |lease, generation| {
        let mut pending = lease.clipboard.pending.lock();
        if matches!(*pending, Some(Gesture::Press)) {
            *pending = Some(Gesture::Awaiting {
                peer: target,
                generation,
                start: Instant::now(),
            });
        }
    });
}

pub(in crate::live::plugins) fn access(
    state: &std::sync::Arc<State>,
    id: &PluginId,
    write: Option<&str>,
) -> Result<Option<String>, CallError> {
    let denied = || {
        CallError::new(
            "unavailable",
            "clipboard requires a current foreground gesture",
        )
    };
    let Some(text) = write else {
        return input::with_press(id, |lease, generation| {
            let adapter = lease.clipboard.adapter.get().ok_or_else(denied)?;
            if !matches!(lease.clipboard.pending.lock().take(), Some(Gesture::Press)) {
                return Err(denied());
            }
            let value = (adapter.read)();
            if value.as_ref().is_some_and(|s| s.len() > 1024) {
                return Err(CallError::new("tooLarge", "clipboard text exceeds 1 KiB"));
            }
            lease
                .current(generation)
                .then_some(value)
                .ok_or_else(denied)
        })
        .ok_or_else(denied)?;
    };

    if !crate::live::approval::clipboard_text(text) {
        return Err(denied());
    }
    // A local confirmation can accept incoming text without authorizing
    // future writes from the sender. Never use this path on a background event.
    if let Some(result) = input::with_press(id, |lease, generation| {
        let adapter = lease.clipboard.adapter.get().ok_or_else(denied)?;
        if !matches!(lease.clipboard.pending.lock().take(), Some(Gesture::Press))
            || !lease.current(generation)
        {
            return Err(denied());
        }
        (adapter.write)(text.to_owned())
            .then_some(None)
            .ok_or_else(denied)
    }) {
        return result;
    }
    let incoming = state
        .events
        .prepare_action(id, ReviewAction::WriteClipboard)
        .map_err(|_| denied())?;
    state
        .write_clipboard_response(id, incoming.peer(), incoming.revision(), text)
        .unwrap_or(false)
        .then_some(None)
        .ok_or_else(denied)
}

impl State {
    // Return None for an unsolicited write, which on desktop still has to
    // follow the ordinary remote action policy. A reply must never paste.
    pub(in crate::live) fn write_clipboard_response(
        &self,
        id: &PluginId,
        peer_id: DeviceId,
        revision: i64,
        text: &str,
    ) -> Option<bool> {
        let lease = self.views.lease(id, revision)?;
        let adapter = lease.clipboard.adapter.get()?;
        let mut pending = lease.clipboard.pending.lock();
        let Some(Gesture::Awaiting {
            peer,
            generation,
            start,
        }) = pending.as_ref()
        else {
            return None;
        };
        if *peer != peer_id {
            return None;
        }
        let valid = start.elapsed() <= Duration::from_secs(40)
            && lease.current(*generation)
            && crate::live::approval::clipboard_text(text);
        pending.take();
        drop(pending);
        Some(valid && (adapter.write)(text.to_owned()))
    }
}
