//! Project live incoming jobs into the same task contract as outgoing jobs.
use super::{State, Transfer, TransferId, TransferState};
use crate::PluginKey;
use serde_json::{Value, json};

impl State {
    pub(in crate::live) fn incoming_tasks(&self, owner: &PluginKey) -> Vec<Value> {
        self.transfers
            .snapshot()
            .iter()
            .filter(|row| row.owned_by(owner))
            .map(Transfer::task)
            .collect()
    }

    pub(in crate::live) fn incoming_task(
        &self,
        owner: &PluginKey,
        id: TransferId,
    ) -> Option<Transfer> {
        self.transfers
            .snapshot()
            .iter()
            .find(|row| row.owned_by(owner) && row.id.as_uuid() == id.as_uuid())
            .cloned()
    }
}

impl Transfer {
    fn owned_by(&self, owner: &PluginKey) -> bool {
        self.file.as_ref().is_some_and(|file| file.owner == *owner)
    }

    pub(in crate::live) fn task(&self) -> Value {
        use TransferState::*;
        let phase = match self.status {
            Pending => "pending",
            Requesting => "waiting",
            Receiving if self.received == self.total => "verifying",
            Receiving => "transferring",
            Received => "completed",
            Cancelling => "cancelling",
            Cancelled => "cancelled",
            Declined => "declined",
            Expired => "expired",
            StorageFull => "file_quota",
            WriteDenied | StorageFailed => "storageFailed",
            _ => "failed",
        };
        let mut value = json!({
            "id":self.id, "state":phase, "received":self.received, "total":self.total,
            "direction":if self.requested_by().is_some() {"pull"} else {"receive"},
            "peer":self.peer, "name":&*self.file_name, "startedMs":self.started_at.unix_timestamp_nanos()/1_000_000,
            "cancellable":matches!(self.status, Pending | Requesting | Receiving)
        });
        if let RequestFailed(issue) = self.status {
            value["state"] = json!(issue);
        }
        if self.status == Received
            && let Some(delivery) = &self.file
        {
            value["fileId"] = json!(delivery.file_id);
        }
        value
    }
}
