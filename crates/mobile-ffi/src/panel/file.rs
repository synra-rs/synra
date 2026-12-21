//! The system picker, streaming copy and native consent share one revocable click.
use super::{MobileError, Panel, RequestId};
use std::{
    fs::File,
    io::{Seek, Write},
};
use synra_host::{FileChoice, FileDialog};

const MAX_CHUNK: usize = 128 * 1024;
const MAX_SELECTION: u64 = 256 * 1024 * 1024;

#[derive(uniffi::Record)]
pub struct FilePicker {
    pub token: String,
    pub remaining_ms: u64,
    pub limit: u64,
}

#[derive(uniffi::Record)]
pub struct FileOffer {
    pub token: String,
    pub plugin_id: String,
    pub peer_id: String,
    pub peer_name: String,
    pub label: String,
    pub size: u64,
    pub remaining_ms: u64,
}

pub(super) struct PendingFile {
    id: String,
    step: Option<Step>,
}

enum Step {
    Copy {
        dialog: FileDialog,
        file: File,
        bytes: u64,
    },
    Confirm(FileChoice),
}

impl Panel {
    // A missing step denotes work in progress. No IO holds the page lock.
    fn take_copy(&self, id: &str) -> Result<(FileDialog, File, u64), MobileError> {
        let mut guard = self.current.lock();
        let pending = guard
            .as_mut()
            .filter(|p| p.page.session().is_some())
            .and_then(|p| p.file.as_mut())
            .filter(|f| f.id == id)
            .ok_or(MobileError::Stale)?;
        match pending.step.take_if(|s| matches!(s, Step::Copy { .. })) {
            Some(Step::Copy {
                dialog,
                file,
                bytes,
            }) if !dialog.remaining().is_zero() => Ok((dialog, file, bytes)),
            _ => Err(MobileError::Stale),
        }
    }

    fn restore(&self, id: &str, step: Step) -> Result<(), MobileError> {
        let mut guard = self.current.lock();
        let pending = guard
            .as_mut()
            .filter(|p| p.page.session().is_some())
            .and_then(|p| p.file.as_mut())
            .filter(|f| f.id == id && f.step.is_none())
            .ok_or(MobileError::Stale)?;
        pending.step = Some(step);
        Ok(())
    }
}

#[uniffi::export]
impl Panel {
    /// Background preflight. Only the native picker may subsequently supply bytes.
    pub fn begin_file(&self, token: String, node: u32) -> Result<FilePicker, MobileError> {
        let id = RequestId::new().to_string();
        let request = {
            let mut guard = self.current.lock();
            let live = guard
                .as_mut()
                .filter(|p| !token.is_empty() && p.token == token && p.sync.is_none())
                .ok_or(MobileError::Stale)?;
            let click = live
                .page
                .session()
                .and_then(|s| s.activation(node))
                .ok_or(MobileError::Stale)?;
            let request = live
                .page
                .begin_file(&click)
                .ok()
                .flatten()
                .ok_or(MobileError::Unavailable)?;
            live.token.clear();
            live.file = Some(PendingFile {
                id: id.clone(),
                step: None,
            });
            request
        };
        let dialog = request.prepare().map_err(|_| MobileError::Unavailable)?;
        let file = tempfile::tempfile_in(&self.directory).map_err(|_| MobileError::Attachment)?;
        let remaining_ms = dialog.remaining().as_millis() as u64;
        self.restore(
            &id,
            Step::Copy {
                dialog,
                file,
                bytes: 0,
            },
        )?;
        Ok(FilePicker {
            token: id,
            remaining_ms,
            limit: MAX_SELECTION,
        })
    }

    pub fn append_file(&self, token: String, chunk: Vec<u8>) -> Result<(), MobileError> {
        let (dialog, mut file, bytes) = self.take_copy(&token)?;
        if chunk.is_empty() || chunk.len() > MAX_CHUNK || bytes + chunk.len() as u64 > MAX_SELECTION
        {
            return Err(MobileError::TooLarge);
        }
        file.write_all(&chunk)
            .map_err(|_| MobileError::Attachment)?;
        self.restore(
            &token,
            Step::Copy {
                dialog,
                file,
                bytes: bytes + chunk.len() as u64,
            },
        )
    }

    pub fn finish_file(&self, token: String, label: String) -> Result<FileOffer, MobileError> {
        let (dialog, mut file, _) = self.take_copy(&token)?;
        file.rewind().map_err(|_| MobileError::Attachment)?;
        let choice = dialog
            .choose_open(file, &label)
            .map_err(|_| MobileError::Attachment)?;
        let offer = FileOffer {
            token: token.clone(),
            plugin_id: self
                .current
                .lock()
                .as_ref()
                .ok_or(MobileError::Stale)?
                .page
                .key()
                .id
                .to_string(),
            peer_id: choice.peer().to_string(),
            peer_name: choice.device_name().to_owned(),
            label: choice.file_name().to_owned(),
            size: choice.size(),
            remaining_ms: choice.remaining().as_millis() as u64,
        };
        self.restore(&token, Step::Confirm(choice))?;
        Ok(offer)
    }

    pub fn send_problem(&self, token: String) -> Option<crate::SendProblem> {
        let expired = Some(crate::SendProblem::Expired);
        let Some(host) = self.host.upgrade() else {
            return expired;
        };
        let snapshot = host.snapshot();
        let guard = self.current.lock();
        let Some(live) = guard.as_ref() else {
            return expired;
        };
        if let Some(sync) = &live.sync {
            return sync.issue(&token, &snapshot);
        }
        match live
            .file
            .as_ref()
            .filter(|p| p.id == token)
            .and_then(|p| p.step.as_ref())
        {
            Some(Step::Confirm(choice)) => choice.issue(&snapshot).map(Into::into),
            _ => expired,
        }
    }

    /// Cancelling at any point rereads the page. Only a sealed file can be submitted.
    pub async fn decide_file(
        &self,
        token: String,
        send: bool,
    ) -> Result<super::PanelTree, MobileError> {
        let snapshot = if send {
            Some(self.host.upgrade().ok_or(MobileError::Stale)?.snapshot())
        } else {
            None
        };
        let wait = {
            let mut guard = self.current.lock();
            let live = guard.as_mut().ok_or(MobileError::Stale)?;
            let pending = live
                .file
                .take_if(|f| f.id == token && (!send || matches!(f.step, Some(Step::Confirm(_)))))
                .ok_or(MobileError::Stale)?;
            let wait: std::pin::Pin<Box<dyn Future<Output = super::PageUpdate> + Send>> =
                if let (Some(snapshot), Some(Step::Confirm(choice))) = (snapshot, pending.step) {
                    if choice.issue(&snapshot).is_some() {
                        return Err(MobileError::Stale);
                    }
                    Box::pin(
                        live.page
                            .confirm_file(choice)
                            .map_err(|_| MobileError::Stale)?,
                    )
                } else {
                    Box::pin(live.page.refresh().map_err(|_| MobileError::Page)?)
                };
            wait
        };
        self.publish(wait.await)
    }
}
