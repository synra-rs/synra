//! Only the desktop receiver can initialize a pointer, after pairing and plugin authorization.
//! No native adapter is installed for loopback profiles.
use std::sync::{Arc, Weak};

use anyhow::{Context, Result, ensure};
use synra_capability::Capability;
use synra_core::{
    PeerLink,
    input::{Policy, Receiver},
};
use synra_platform::pointer::Factory;
use synra_protocol::PluginId;

use super::{Host, State, plugins::permits};
use crate::{DeviceId, PointerPhase, PointerSession, SessionId};

#[derive(Clone, Copy, Debug)]
pub enum PointerAction {
    Accept(SessionId),
    Decline(SessionId),
    Stop(SessionId),
}

struct ReceiverPolicy {
    state: Weak<State>,
    permission: Capability,
    // Grant rows are immutable for one authority revision. Never cache pairing,
    // enabled/trusted state, active membership or the result of a failed check.
    verified: parking_lot::Mutex<Option<(PluginId, i64)>>,
}

impl ReceiverPolicy {
    fn check(&self, peer: DeviceId, plugin: &PluginId) -> Result<i64> {
        let state = self.state.upgrade().context("host stopped")?;
        ensure!(!state.stop.is_cancelled(), "host stopped");
        let db = state.db.lock();
        ensure!(
            db.paired_device(&peer.to_string())?
                .is_some_and(|row| !row.blocked),
            "device not paired"
        );
        let current = db
            .plugin_authority(plugin.as_str())?
            .context("unknown plugin")?;
        ensure!(current.permits_ui(), "pointer permission required");
        let mut verified = self.verified.lock();
        let revision = current.revision;
        if !verified
            .as_ref()
            .is_some_and(|(id, rev)| id == plugin && *rev == revision)
        {
            let auth = db
                .plugin_ui_snapshot(plugin.as_str())?
                .context("unknown plugin")?;
            ensure!(
                auth.authority == current && permits(&auth.grants, &self.permission),
                "pointer permission required"
            );
            *verified = Some((plugin.clone(), revision));
        }
        drop(verified);
        drop(db);
        ensure!(
            state
                .library
                .lock()
                .find_by_id(plugin.as_str())
                .is_some_and(|card| card.active && card.key.revision == revision),
            "plugin inactive"
        );
        Ok(revision)
    }
}

impl Policy for ReceiverPolicy {
    fn authorize(&self, peer: DeviceId, plugin: &PluginId, receiving: bool) -> Result<i64, String> {
        if !receiving {
            return Err("receiver only".into());
        }
        self.check(peer, plugin)
            .map_err(|_| "pointer control unavailable".into())
    }

    fn peer_name(&self, peer: DeviceId) -> String {
        self.state
            .upgrade()
            .and_then(|s| s.db.lock().paired_device(&peer.to_string()).ok().flatten())
            .map(|row| row.display_name)
            .unwrap_or_else(|| peer.to_string())
    }

    fn connect(&self, _: DeviceId) -> Result<PeerLink, String> {
        Err("receiver only".into())
    }
}

impl State {
    pub(super) fn register_pointer(self: &Arc<Self>, factory: Arc<Factory>) -> Result<()> {
        let policy = ReceiverPolicy {
            state: Arc::downgrade(self),
            permission: Capability::parse("platform:control-pointer")?,
            verified: parking_lot::Mutex::default(),
        };
        let wake = self.signals.progress();
        let receiver = Receiver::new(
            Arc::new(policy),
            factory,
            Arc::new(move |_| {
                let _ = wake.try_send(());
            }),
        );
        let mut kernel = self.kernel.lock();
        ensure!(
            kernel.input_receiver().is_none(),
            "pointer already registered"
        );
        kernel.set_input_receiver(Arc::new(receiver));
        Ok(())
    }

    pub(super) fn pointer_receiver(&self) -> Option<Arc<Receiver>> {
        self.kernel.lock().input_receiver()
    }

    /// Core has already checked the pairing, active plugin and pointer grant
    /// before notifying us. Decide off the notification stack (decide republishes).
    /// Core checks the same revision again before opening the OS adapter.
    pub(super) fn visible_pointer(&self) -> Option<PointerSession> {
        let receiver = self.pointer_receiver()?;
        let session = receiver.snapshot()?;
        if session.phase == PointerPhase::Pending {
            receiver.decide(session.session, !self.stop.is_cancelled());
            // The resulting notification will publish the connection state.
            return None;
        }
        Some(session)
    }

    pub(super) fn pointer_snapshot(&self) -> Option<PointerSession> {
        self.pointer_receiver()?.snapshot()
    }

    pub(super) fn stop_pointer_if(&self, matches: impl FnOnce(&PointerSession) -> bool) {
        if let Some(receiver) = self.pointer_receiver()
            && let Some(session) = receiver.snapshot().filter(matches)
        {
            receiver.stop(session.session);
        }
    }

    pub(super) fn stop_pointer(&self) {
        self.stop_pointer_if(|_| true);
    }
}

impl Host {
    /// Decisions name the receiver's fresh local session, never a remote identifier.
    pub fn pointer(&self, action: PointerAction) -> Result<()> {
        let receiver = self
            .running
            .lock()
            .as_ref()
            .filter(|live| !live.state.stop.is_cancelled())
            .and_then(|live| live.state.pointer_receiver())
            .context("本机不支持指针控制")?;
        match action {
            PointerAction::Accept(id) | PointerAction::Decline(id) => {
                ensure!(
                    receiver.decide(id, matches!(action, PointerAction::Accept(_))),
                    "控制请求已失效"
                );
            }
            PointerAction::Stop(id) => {
                ensure!(
                    receiver
                        .snapshot()
                        .is_some_and(|p| p.session == id && p.phase != PointerPhase::Ended),
                    "控制已结束"
                );
                receiver.stop(id);
            }
        }
        Ok(())
    }
}
