//! A direct request binds to the requesting peer and to one foreground
//! Explorer window. No path, file name or bytes cross the Wasm boundary.
use super::{CallError, Effect, Granted, Network, PluginKey, ReviewAction, State};
use crate::live::attachments::Recipient;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use synra_protocol::{PluginId, RequestId};

type Read = Box<dyn FnOnce() -> Option<PathBuf> + Send>;
pub(super) type Source = Arc<dyn Fn() -> Option<Read> + Send + Sync>;

pub(super) fn source(_network: Network) -> Option<Source> {
    #[cfg(windows)]
    if _network != Network::Loopback {
        return Some(Arc::new(explorer));
    }
    None
}

#[cfg(any(test, feature = "test-peer"))]
impl super::Host {
    pub fn record_selected_file(&self, path: PathBuf) -> anyhow::Result<()> {
        let running = self.running.lock();
        let state = &running
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("host stopped"))?
            .state;
        anyhow::ensure!(
            state.simulation.is_some(),
            "requires an isolated loopback profile"
        );
        *state.approval.file_source.lock() = Some(Arc::new(move || {
            let selected = path.clone();
            Some(Box::new(move || Some(selected)))
        }));
        Ok(())
    }
}

impl State {
    pub(in crate::live) fn can_select_file(&self) -> bool {
        self.approval.file_source.lock().is_some()
    }

    pub(in crate::live) fn queue_selected_file(
        self: &Arc<Self>,
        plugin: &PluginId,
        limit: u32,
    ) -> Result<RequestId, CallError> {
        let denied = || CallError::new(CallError::CAPABILITY_DENIED, "file selection unavailable");
        let action = ReviewAction::SendSelection;
        let ticket = self
            .events
            .prepare_action(plugin, action)
            .map_err(|_| denied())?;
        let key = PluginKey {
            id: plugin.clone(),
            revision: ticket.revision(),
        };
        let recipient = Recipient::new(self, key, ticket.peer()).map_err(|_| denied())?;
        let source = self
            .approval
            .file_source
            .lock()
            .clone()
            .ok_or_else(denied)?;
        let read = source().ok_or_else(|| CallError::new("missing", "no foreground file"))?;
        let state = Arc::downgrade(self);
        let sender = plugin.clone();
        let deadline = Instant::now() + Duration::from_secs(2);
        let effect = Effect::Apply(Box::new(move |_| {
            let Some(path) = read() else { return false };
            if Instant::now() >= deadline {
                return false;
            }
            let Some(host) = state.upgrade() else {
                return false;
            };
            let Ok(file) = recipient.choose(&path).and_then(|s| s.approve()) else {
                return false;
            };
            host.send_attachment(&sender, file.handle(), limit).is_ok()
        }));
        let id = ticket.id();
        self.granted
            .try_send(Granted {
                ticket,
                action,
                text: "".into(),
                effect,
                plugin: plugin.clone(),
                deadline,
            })
            .map_err(|_| CallError::new("busy", "system action queue busy"))?;
        Ok(id)
    }
}

#[cfg(windows)]
fn explorer() -> Option<Read> {
    use super::{foreground::Window, fresh};
    use clipboard_win::{formats, raw};
    use std::path::{Component, Prefix};
    use uiautomation::UIAutomation;
    use winsafe::{self as w, co};
    let (target, _) = Window::capture()?;
    if target.executable != "explorer.exe" || target.window.GetClassName().ok()? != "CabinetWClass"
    {
        return None;
    }
    Some(Box::new(move || {
        let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).ok()?;
        let client = UIAutomation::new_direct().ok()?;
        let deadline = Instant::now() + Duration::from_secs(1);
        fresh::read(&client, &target, deadline, || {
            if raw::size(formats::CF_HDROP)?.get() > 65536 {
                return None;
            }
            let mut files = Vec::new();
            if raw::get_file_list_path(&mut files).ok()? != 1 {
                return None;
            }
            let path = files.pop()?;
            let Component::Prefix(prefix) = path.components().next()? else {
                return None;
            };
            (path.is_absolute() && matches!(prefix.kind(), Prefix::Disk(_))).then_some(path)
        })
    }))
}
