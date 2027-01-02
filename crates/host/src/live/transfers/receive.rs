use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use synra_core::{
    SessionError, listener::IncomingTransfer, supervisor::Cancellation, transfer::TransferError,
};
use synra_protocol::{RequestId, session::TransferMeta};
use synra_store::sqlite::now_ms;

use super::{IncomingBundle, State, Transfer, TransferState};

const OFFER_TIMEOUT: Duration = Duration::from_secs(120);
use crate::live::progress::Interval;

/// Preserve Unicode in the prompt. Refuse path components, invisible control
/// characters and directional overrides before presenting a suggested name.
pub(in crate::live) fn name(raw: &str) -> Option<Arc<str>> {
    if raw.trim().is_empty()
        || raw.ends_with(['.', ' '])
        || raw.len() > 180
        || raw.chars().any(|c| {
            c.is_control()
                || r#"<>:"/\|?*"#.contains(c)
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return None;
    }
    Some(Arc::from(raw))
}

impl State {
    pub(in crate::live) fn receive(&self, mut file: IncomingTransfer, socket: Cancellation) {
        let delivery = match &file.request().meta {
            TransferMeta::PluginFile { plugin_id, .. } => match self.destination(plugin_id) {
                Ok(target) => Some(target),
                Err(reason) => {
                    let _ = file.reject(reason, now_ms());
                    return;
                }
            },
            TransferMeta::PluginBundle { .. } => None,
            _ => return,
        };
        let owner = delivery.as_ref().map(|d| d.owner.clone());
        let Some(id) = self.admit(&file, socket, delivery) else {
            let _ = file.refuse(now_ms());
            return;
        };
        if let Some(owner) = &owner {
            self.views.transfer(owner);
        }
        let interactive = file.request().wait_for_approval.then_some(&mut file);
        let result = if self.transfers.wait(id, interactive) {
            Some(self.store(id, file, None))
        } else {
            let _ = file.refuse(now_ms());
            None
        };
        use crate::diagnostics::Event;
        if let Some(status) = self.transfers.finish(id, result) {
            if let Some(owner) = owner {
                self.views.transfer(&owner);
            }
            self.journal.record(match status {
                TransferState::Received => Event::Received,
                TransferState::Declined | TransferState::Cancelled => Event::TransferStopped,
                TransferState::Expired => Event::TransferExpired,
                _ => Event::TransferFailed,
            });
        }
    }

    fn admit(
        &self,
        file: &IncomingTransfer,
        socket: Cancellation,
        delivery: Option<super::Delivery>,
    ) -> Option<RequestId> {
        let peer = file.peer();
        // Same lock order as unpair. Either it sees this registration and
        // interrupts it, or our read already sees the revoked relationship.
        let started_at =
            time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let db = self.db.lock();
        let row = db.paired_device(&peer.to_string()).ok()??;
        if row.blocked || self.stop.is_cancelled() {
            return None;
        }
        let (file_name, bundle) = match &file.request().meta {
            TransferMeta::PluginFile { file_name, .. } => (name(file_name)?, None),
            TransferMeta::PluginBundle { plugin_id, version } => {
                if self.plugins_paused || db.active_plugin(plugin_id.as_str()).ok()?.is_some() {
                    return None;
                }
                let bundle = IncomingBundle {
                    peer,
                    paired_at: row.paired_at_ms,
                    staging: None,
                    id: plugin_id.clone(),
                    version: version.clone(),
                    digest: file.request().digest.to_string(),
                };
                (format!("{plugin_id} · {version}").into(), Some(bundle))
            }
            _ => return None,
        };
        let id = RequestId::new();
        let transfer = Transfer {
            file: delivery,
            deferred: false,
            review: None,
            finished: None,
            id,
            bundle,
            remote: file.request().transfer_id,
            peer,
            peer_name: row.display_name.into(),
            address: file.address().ip(),
            file_name,
            total: file.request().byte_length,
            received: 0,
            status: TransferState::Pending,
            started_at,
            saved_path: None,
            deadline: Instant::now() + OFFER_TIMEOUT,
        };
        if let Some(file) = &transfer.file {
            db.file_scope(file.owner.id.as_str(), file.owner.revision)
                .ok()?;
        }
        let registered = self.transfers.register(transfer, socket);
        drop(db);
        if self.stop.is_cancelled() {
            self.transfers.interrupt(None);
        }
        registered.then_some(id)
    }

    pub(super) fn store(
        &self,
        id: RequestId,
        file: IncomingTransfer,
        pull: Option<&super::pull::Request>,
    ) -> anyhow::Result<std::path::PathBuf> {
        anyhow::ensure!(!self.stop.is_cancelled() && self.paired_name(file.peer())?.is_some());
        if let Some(request) = pull {
            request.check(self)?;
        }
        if matches!(file.request().meta, TransferMeta::PluginBundle { .. }) {
            return self.receive_package(id, file);
        }
        let mut staged = match self.prepare_delivery(id, &file) {
            Ok(staged) => staged,
            Err(error) => {
                use synra_protocol::session::TransferAbortReason;
                use synra_store::sqlite::files::FileError;
                let reason = match error.downcast_ref::<FileError>() {
                    Some(FileError::Quota) => TransferAbortReason::FileQuota,
                    Some(FileError::Unavailable) => TransferAbortReason::PluginDenied,
                    _ => TransferAbortReason::IoError,
                };
                let _ = file.reject(reason, now_ms());
                return Err(error);
            }
        };
        let destination = staged.path.clone();
        let owner = staged.owner.clone();
        let progress = Interval::default();
        let path = file.receive(
            &destination,
            now_ms,
            |received| {
                if progress.ready() {
                    self.transfers.progress(id, received);
                    if let Some(request) = pull
                        && request.check(self).is_err()
                    {
                        request.stop.cancel();
                    }
                    self.views.transfer(&owner);
                }
            },
            |_| {
                if let Some(request) = pull {
                    request
                        .check(self)
                        .map_err(|_| std::io::ErrorKind::Interrupted)?;
                }
                if self.stop.is_cancelled() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                staged.publish(Some(id))
            },
        )?;
        Ok(path)
    }

    fn receive_package(
        &self,
        id: RequestId,
        file: IncomingTransfer,
    ) -> anyhow::Result<std::path::PathBuf> {
        let area = match tempfile::Builder::new()
            .prefix("install-")
            .tempdir_in(&self.directory)
        {
            Ok(area) => area,
            Err(error) => {
                let _ = file.storage_unavailable(now_ms());
                return Err(error.into());
            }
        };
        let destination = area.path().join("plugin.synra");
        let progress = Interval::default();
        let path = file.receive(
            &destination,
            now_ms,
            |bytes| {
                if progress.ready() {
                    self.transfers.progress(id, bytes);
                }
            },
            |waiting| {
                if let Err(error) = self.install_incoming(id, &destination, waiting) {
                    self.transfers.installation_error(id);
                    return Err(if self.transfers.declined(id) {
                        std::io::ErrorKind::Interrupted.into()
                    } else {
                        std::io::Error::other(error)
                    });
                }
                self.transfers.retain_package(id, area)?;
                Ok(destination.clone())
            },
        )?;
        Ok(path)
    }
}

/// Discard OS messages and paths before the transfer enters a UI snapshot.
pub(super) fn failure(error: &anyhow::Error) -> TransferState {
    use std::io::{Error, ErrorKind};
    if let Some(issue) = error.downcast_ref::<super::pull::FileFailure>() {
        return TransferState::RequestFailed(issue.0);
    }
    if matches!(
        error.downcast_ref::<synra_store::sqlite::files::FileError>(),
        Some(synra_store::sqlite::files::FileError::Quota)
    ) {
        return TransferState::StorageFull;
    }
    let kind = match error.downcast_ref::<SessionError>() {
        Some(SessionError::Transfer(TransferError::Write { kind, .. })) => *kind,
        Some(SessionError::Transfer(TransferError::Read { .. })) => {
            return TransferState::StorageFailed;
        }
        Some(_) => return TransferState::Failed,
        None => match error.downcast_ref::<Error>() {
            Some(error) => error.kind(),
            None => return TransferState::Failed,
        },
    };
    match kind {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => TransferState::StorageFull,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => TransferState::WriteDenied,
        _ => TransferState::StorageFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn paths_and_deceptive_display_names_do_not_reach_the_prompt() {
        for file in [
            "",
            "..",
            "test.",
            "../notes",
            r"..\file",
            "x:stream",
            "x\u{202e}doc",
            "a\nb",
        ] {
            assert!(name(file).is_none());
        }
        assert!(name(&"a".repeat(181)).is_none());
        assert_eq!(name("夏天 01.png").as_deref(), Some("夏天 01.png"));
    }
}
