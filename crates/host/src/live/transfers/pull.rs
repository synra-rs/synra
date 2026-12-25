//! One explicit pull can deliver one file into the initiating plugin's space.
use super::{MAX_INCOMING, RequestId, State, Transfer, TransferId, TransferState, file_name};
use crate::live::{
    attachments::{Binding, Recipient},
    plugins::PluginKey,
};
use anyhow::{Context, Result, ensure};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use synra_core::{plugin_events::DeviceEvent, supervisor::Cancellation};
use synra_plugin_host::CallError;
use synra_protocol::{PluginId, session::TransferMeta};

pub(super) struct Request {
    id: RequestId,
    pub(super) route: Binding,
    pub(super) stop: Cancellation,
}

impl State {
    pub(in crate::live) fn start_pull(
        self: &Arc<Self>,
        key: PluginKey,
        id: RequestId,
        event: DeviceEvent,
    ) -> Result<(), CallError> {
        let denied = || CallError::new(CallError::CAPABILITY_DENIED, "请检查设备和文件传输授权");
        let busy = || CallError::new(CallError::QUOTA_EXCEEDED, "接收任务已达上限");
        let peer = event.target();
        if self.attachment_owner(&key.id, "file:transfer:read")?.0 != key
            || self.attachment_owner(&key.id, "file:transfer:receive")?.0 != key
        {
            return Err(denied());
        }
        let (route, name) = Recipient::new(self, key.clone(), peer)
            .map_err(|_| denied())?
            .into_route();
        let request = Request {
            id,
            route,
            stop: Cancellation::new(),
        };
        let row = Transfer {
            id,
            peer,
            peer_name: name.into(),
            address: request.route.address.ip(),
            file_name: "获取文件".into(),
            total: 0,
            received: 0,
            status: TransferState::Requesting,
            started_at: time::OffsetDateTime::now_local()
                .unwrap_or_else(|_| time::OffsetDateTime::now_utc()),
            deadline: Instant::now() + Duration::from_secs(30),
            saved_path: None,
            bundle: None,
            file: Some(super::Delivery::new(key, true)),
            remote: TransferId::new(),
            deferred: false,
            review: None,
            finished: None,
        };
        {
            let db = self.db.lock();
            if db
                .channel_keys(&peer.to_string())
                .map_err(|_| denied())?
                .is_none()
            {
                return Err(CallError::new("pairingRequired", "请重新配对设备"));
            }
            if !self.transfers.register(row, request.stop.clone()) {
                return Err(busy());
            }
        }
        let host = self.clone();
        let mut workers = self.outbound_workers.lock();
        if self.stop.is_cancelled()
            || workers
                .spawn_limited("file-pull", MAX_INCOMING, move || {
                    let result = request.receive(&host, event);
                    host.transfers.finish(id, Some(result));
                    host.views.transfer(&request.route.key);
                })
                .is_err()
        {
            self.transfers.finish(id, None);
            return Err(busy());
        }
        Ok(())
    }

    pub(in crate::live) fn pull_row(
        &self,
        plugin: &PluginId,
        id: TransferId,
        permission: &str,
    ) -> Result<Option<Transfer>, CallError> {
        let rows = self.transfers.snapshot();
        let Some(row) = rows
            .iter()
            .find(|row| row.requested_by().is_some() && row.id.as_uuid() == id.as_uuid())
        else {
            return Ok(None);
        };
        let (owner, _) = self.attachment_owner(plugin, permission)?;
        if row.file.as_ref().map(|f| &f.owner) != Some(&owner) {
            return Err(CallError::new(
                CallError::CAPABILITY_DENIED,
                "获取请求不可用",
            ));
        }
        Ok(Some(row.clone()))
    }
}

impl Request {
    pub(super) fn check(&self, host: &State) -> Result<()> {
        ensure!(!self.stop.is_cancelled() && self.route.current(host) && self.route.online(host));
        Ok(())
    }

    fn receive(&self, host: &State, event: DeviceEvent) -> Result<PathBuf> {
        self.check(host)?;
        let file = event
            .request_file(&host.kernel, self.route.address, &self.stop)
            .map_err(FileFailure)?;
        self.check(host)?;
        ensure!(file.peer() == self.route.peer && file.address() == self.route.address);
        let request = file.request();
        let TransferMeta::PluginFile {
            file_name: name,
            plugin_id,
        } = &request.meta
        else {
            anyhow::bail!("只能获取普通文件")
        };
        ensure!(*plugin_id == self.route.key.id);
        host.transfers.bind_response(
            self.id,
            file.peer(),
            request.transfer_id,
            file_name(name).context("文件名不可用")?,
            request.byte_length,
        )?;
        host.views.transfer(&self.route.key);
        host.store(self.id, file, Some(self))
    }
}

#[derive(Debug)]
pub(super) struct FileFailure(pub(super) synra_core::listener::FileIssue);

impl std::fmt::Display for FileFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "file request failed ({:?})", self.0)
    }
}
impl std::error::Error for FileFailure {}

impl Transfer {
    pub(in crate::live) fn pull_status(&self) -> String {
        use TransferState::*;
        let state = match self.status {
            Requesting => "waiting",
            Receiving if self.received == self.total => "verifying",
            Receiving => "transferring",
            Received => "completed",
            Cancelling => "cancelling",
            Cancelled => "cancelled",
            Expired => "expired",
            StorageFull | WriteDenied | StorageFailed => "storageFailed",
            RequestFailed(issue) => return serde_json::json!({"state":issue}).to_string(),
            _ => "failed",
        };
        serde_json::json!({"state":state,"received":self.received,"total":self.total}).to_string()
    }
}
