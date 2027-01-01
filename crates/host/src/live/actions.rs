use anyhow::{Context, Result, bail, ensure};
use synra_core::pairing_dial::{self, Finished};
use synra_protocol::session::PlatformKind;
use synra_store::{Paired, sqlite::now_ms};

use super::{Event, Host, Running, network::platform};
use crate::{DeviceId, RequestId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceChange {
    Forget,
    Unblock,
    RemoveHistory,
}

/// A response always names the exact local request displayed to the user.
#[derive(Debug, Clone, Copy)]
pub enum PairingAction {
    Start(DeviceId),
    Accept(RequestId),
    Decline(RequestId),
    Block(RequestId),
    Cancel(RequestId),
}

impl Host {
    /// Exchange discovery packets between two isolated profiles on this machine.
    pub fn discover_local(&self, peer: &Self) -> Result<()> {
        let target = {
            let running = peer.running.lock();
            let state = &running.as_ref().context("对方宿主已停止")?.state;
            state.discovery.lock().responder_address()?
        };
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        let service = state.discovery.lock();
        ensure!(
            target.ip().is_loopback() && service.responder_address()?.ip().is_loopback(),
            "需要两个回环宿主"
        );
        service.query_loopback(target.port())?;
        Ok(())
    }

    /// Commands are serialized, network handshakes are offloaded to a bounded worker.
    pub fn pairing(&self, action: PairingAction) -> Result<()> {
        let mut live = self.running.lock();
        let runtime = live.as_mut().context("宿主已停止")?;
        let state = &runtime.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        let desk = state.kernel.lock().pairing();
        match action {
            PairingAction::Start(peer) => return runtime.begin(peer),
            PairingAction::Cancel(id) => {
                desk.cancel_offer(id)
                    .map_err(|_| anyhow::anyhow!("请求已失效"))?;
                state.report(Event::Cancelled);
            }
            PairingAction::Accept(id) | PairingAction::Decline(id) | PairingAction::Block(id) => {
                let ask = desk
                    .ask()
                    .filter(|ask| ask.id == id)
                    .context("请求已失效")?;
                let accept = matches!(action, PairingAction::Accept(_));
                if accept {
                    let current = state.db.lock().paired_device(&ask.peer.to_string())?;
                    ensure!(
                        match current {
                            None => ask.replacing.is_none(),
                            Some(row) => !row.blocked && ask.replacing == Some(row.paired_at_ms),
                        },
                        "设备关系已变化"
                    );
                }
                desk.respond_to(id, accept)
                    .map_err(|_| anyhow::anyhow!("请求已失效"))?;
                if matches!(action, PairingAction::Block(_)) {
                    state.db.lock().block_device(&Paired {
                        device_id: ask.peer.to_string(),
                        display_name: ask.peer_name,
                        platform: platform(ask.peer_platform).into(),
                        features: "[]".into(),
                        address: None,
                        paired_at_ms: now_ms(),
                    })?;
                    state.end_relationship(ask.peer, Event::Blocked);
                } else if !accept {
                    state.report(Event::Declined);
                }
            }
        }
        Ok(())
    }

    pub fn clear_seen_history(&self, history: &crate::directory::SeenHistory) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        ensure!(
            history.matches(&self.snapshot()),
            "曾见记录已变化，请重新确认"
        );
        let rows: Vec<_> = history
            .rows
            .iter()
            .map(|(id, name)| (id.to_string(), name.as_str()))
            .collect();
        // Serialize with discovery until the checked batch has committed.
        let kernel = state.kernel.lock();
        ensure!(kernel.pairing().pending().is_none(), "请先处理配对请求");
        let now = now_ms();
        ensure!(
            history
                .rows
                .iter()
                .all(|(id, _)| kernel.recent_address(*id, now).is_none()),
            "设备已重新出现在附近，请重新确认"
        );
        ensure!(
            state.db.lock().forget_seen_devices(&rows)?,
            "曾见记录已变化，请重新确认"
        );
        drop(kernel);
        state.report(Event::HistoryRemoved);
        Ok(())
    }

    /// Recheck the confirmed label and relationship against the stored row.
    /// The card on screen may lag a discovery update or a pairing prompt.
    pub fn remove_relationship(
        &self,
        peer: DeviceId,
        name: &str,
        change: DeviceChange,
    ) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        let kernel = state.kernel.lock();
        ensure!(kernel.pairing().pending().is_none(), "请先处理配对请求");
        if change == DeviceChange::RemoveHistory {
            ensure!(
                kernel.recent_address(peer, now_ms()).is_none(),
                "设备已重新出现在附近"
            );
            ensure!(
                state
                    .db
                    .lock()
                    .forget_seen_device(&peer.to_string(), name)?,
                "设备记录已变化，请重新确认"
            );
            drop(kernel);
            state.report(Event::HistoryRemoved);
            return Ok(());
        }
        let local = kernel.device_id();
        drop(kernel);
        let db = state.db.lock();
        let id = peer.to_string();
        let blocked = change == DeviceChange::Unblock;
        ensure!(
            db.paired_device(&id)?
                .is_some_and(|row| row.blocked == blocked && row.display_name == name),
            "设备关系或名称已变化，请重新确认"
        );
        if let Some(keys) = db.channel_keys(&id)? {
            ensure!(
                synra_core::listener::revocation::enqueue(&db, local, peer, &keys)?,
                "设备关系已变化，请重新确认"
            );
            state.revocations.schedule(peer);
        } else {
            ensure!(db.unpair_device(&id)?, "设备记录已移除");
        }
        drop(db);
        state.end_relationship(
            peer,
            if blocked {
                Event::Unblocked
            } else {
                Event::Forgotten
            },
        );
        Ok(())
    }
}

impl Running {
    fn begin(&mut self, peer: DeviceId) -> Result<()> {
        let (desk, address, name, platform) = {
            let host = self.state.kernel.lock();
            ensure!(host.device_id() != peer, "无法与本机配对");
            let address = host
                .recent_address(peer, now_ms())
                .context("设备暂时不可达，请重新扫描")?;
            let entry = host.discovery().get(peer).context("未发现此设备")?;
            (
                host.pairing(),
                address,
                entry.display_name.clone(),
                entry.platform.unwrap_or(PlatformKind::Desktop),
            )
        };
        // The verified code is not visible yet while the handshake is in progress.
        // Repeated taps on the same device must not start a second connection.
        if desk.offer().is_some_and(|offer| offer.peer == peer) {
            return Ok(());
        }
        let known = self
            .state
            .db
            .lock()
            .paired_device(&peer.to_string())?
            .is_some();
        ensure!(!known, "设备已配对或已屏蔽");
        let offer = desk
            .begin(peer, name, platform, false)
            .map_err(|_| anyhow::anyhow!("当前已有配对请求"))?;
        let id = offer.id;
        if let Err(error) = self.spawn("pair", move |state| {
            state.deliver_revocation(peer, address);
            let outcome = pairing_dial::dial(&state.kernel, address, &offer, &state.directory);
            match outcome {
                Ok(Finished::Paired) => state.report(Event::Paired),
                Ok(Finished::Cancelled) => state.report(Event::Cancelled),
                Ok(Finished::Refused) => state.report(Event::Refused),
                Ok(Finished::TimedOut) => state.report(Event::PairTimeout),
                Err(pairing_dial::DialError::Store) => state.report(Event::PairStore),
                Err(pairing_dial::DialError::InvalidResponse) => state.report(Event::PairInvalid),
                Err(_) => state.report(Event::PairConnect),
            }
        }) {
            let _ = desk.cancel_offer(id);
            bail!(error);
        }
        Ok(())
    }
}
