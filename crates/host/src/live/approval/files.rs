//! A direct request binds to the requesting peer and to one foreground
//! Explorer window. No path, file name or bytes cross the Wasm boundary.
use super::{CallError, Effect, Granted, Network, PluginKey, ReviewAction, State};
use crate::live::attachments::Recipient;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use synra_core::listener::{FileIssue, MAX_REQUESTED_FILE};
use synra_protocol::{PluginId, RequestId};

type Read = Box<dyn FnOnce() -> Result<PathBuf, FileIssue> + Send>;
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
        self.record_file_provider(Arc::new(move || Some(path.clone())))
    }

    /// A delayed provider lets loopback tests cancel before a file is available.
    pub fn record_file_provider(
        &self,
        provider: Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    ) -> anyhow::Result<()> {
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
            let read = provider.clone();
            Some(Box::new(move || read().ok_or(FileIssue::NoSelection)))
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
        let mut ticket = self
            .events
            .prepare_action(plugin, action)
            .map_err(|_| denied())?;
        let link = ticket.take_file_reply().ok_or_else(denied)?;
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
        let read = source();
        let state = Arc::downgrade(self);
        let sender = plugin.clone();
        let deadline = Instant::now() + Duration::from_secs(2);
        let effect = Effect::Apply(Box::new(move |_| {
            let selection = read
                .ok_or(FileIssue::NoSelection)
                .and_then(|read| read())
                .and_then(validate);
            let path = match selection {
                Ok(path) => path,
                Err(issue) => {
                    link.decline_file(issue);
                    return false;
                }
            };
            if Instant::now() >= deadline {
                return false;
            }
            let Some(host) = state.upgrade() else {
                return false;
            };
            let Ok(file) = recipient.choose(&path).and_then(|s| s.approve()) else {
                link.decline_file(FileIssue::Unreadable);
                return false;
            };
            host.send_file_reply(&sender, file.handle(), limit, Some(link))
                .is_ok()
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

fn validate(path: PathBuf) -> Result<PathBuf, FileIssue> {
    let metadata = path.symlink_metadata().map_err(|_| FileIssue::Unreadable)?;
    if !metadata.is_file() {
        return Err(FileIssue::NotFile);
    }
    if metadata.len() > MAX_REQUESTED_FILE {
        return Err(FileIssue::TooLarge);
    }
    Ok(path)
}

#[cfg(windows)]
fn explorer() -> Option<Read> {
    use super::{foreground::Window, fresh};
    use clipboard_win::{formats, raw};
    use std::path::{Component, Prefix};
    use uiautomation::UIAutomation;
    use winsafe::{self as w, co};
    let (target, _) = Window::capture()?;
    if !target.executable()?.eq_ignore_ascii_case("explorer.exe")
        || target.window.GetClassName().ok()? != "CabinetWClass"
    {
        return None;
    }
    Some(Box::new(move || {
        let _com =
            w::CoInitializeEx(co::COINIT::MULTITHREADED).map_err(|_| FileIssue::Unreadable)?;
        let client = UIAutomation::new_direct().map_err(|_| FileIssue::Unreadable)?;
        let deadline = Instant::now() + Duration::from_secs(1);
        fresh::read(&client, &target, deadline, || {
            if raw::size(formats::CF_HDROP)?.get() > 65536 {
                return None;
            }
            let mut files = Vec::new();
            match raw::get_file_list_path(&mut files).ok()? {
                0 => return None,
                1 => {}
                _ => return Some(Err(FileIssue::Multiple)),
            }
            let path = files.pop()?;
            let Component::Prefix(prefix) = path.components().next()? else {
                return None;
            };
            Some(
                if path.is_absolute() && matches!(prefix.kind(), Prefix::Disk(_)) {
                    Ok(path)
                } else {
                    Err(FileIssue::NotFile)
                },
            )
        })
        .unwrap_or(Err(FileIssue::NoSelection))
    }))
}
