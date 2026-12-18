use std::{sync::atomic::Ordering, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use synra_core::pairing_dial::{self, Finished};
use synra_protocol::session::PlatformKind;
use synra_store::{Paired, sqlite::now_ms};

use super::{Host, Running, network::platform};
use crate::{DeviceId, RequestId};

/// A response always names the exact local request displayed to the user.
#[derive(Debug, Clone, Copy)]
pub enum PairingAction {
    Start(DeviceId),
    Accept(RequestId),
    Decline(RequestId),
    Block(RequestId),
    Cancel(RequestId),
    Forget(DeviceId),
    Unblock(DeviceId),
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

    /// Ask the existing discovery worker to broadcast for one scan window.
    pub fn scan(&self) -> Result<()> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        let window = synra_protocol::limits::SCAN_PASSIVE;
        state.deadline.store(deadline(window), Ordering::Relaxed);
        state.report("已发起局域网扫描");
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
                state.report("已撤回配对");
            }
            PairingAction::Accept(id) | PairingAction::Decline(id) | PairingAction::Block(id) => {
                let ask = desk
                    .ask()
                    .filter(|ask| ask.id == id)
                    .context("请求已失效")?;
                let accept = matches!(action, PairingAction::Accept(_));
                if accept {
                    ensure!(
                        state
                            .db
                            .lock()
                            .paired_device(&ask.peer.to_string())?
                            .is_none(),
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
                    state.report("已屏蔽设备");
                } else if !accept {
                    state.report("已拒绝配对");
                }
            }
            PairingAction::Forget(peer) | PairingAction::Unblock(peer) => {
                let db = state.db.lock();
                let id = peer.to_string();
                let blocked = matches!(action, PairingAction::Unblock(_));
                ensure!(
                    db.paired_device(&id)?
                        .is_some_and(|row| row.blocked == blocked),
                    "设备关系已变化"
                );
                ensure!(db.unpair_device(&id)?, "设备记录已移除");
                state.transfers.interrupt(Some(peer));
                drop(db);
                state.stop_pointer_if(|request| request.peer == peer);
                state.report(if blocked {
                    "已解除屏蔽"
                } else {
                    "已解除本机配对"
                });
            }
        }
        Ok(())
    }
}

fn deadline(window: Duration) -> i64 {
    now_ms().saturating_add(i64::try_from(window.as_millis()).unwrap_or(i64::MAX))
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
            let outcome = pairing_dial::dial(&state.kernel, address, &offer, &state.directory);
            match outcome {
                Ok(Finished::Paired) => state.report("已完成配对"),
                Ok(Finished::Cancelled) => state.report("已撤回配对"),
                Ok(Finished::Refused) => state.report("对方拒绝了配对"),
                Ok(Finished::TimedOut) => state.report("配对请求已超时"),
                Err(pairing_dial::DialError::Store) => state.report("无法保存配对记录"),
                Err(_) => state.report("配对连接失败，请检查对方设备"),
            }
        }) {
            let _ = desk.cancel_offer(id);
            bail!(error);
        }
        Ok(())
    }
}
