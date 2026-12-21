//! One foreground choice. Dropping it cancels without sending any package.
mod failure;
mod send;

pub use failure::SyncFailure;

use std::{
    net::SocketAddr,
    sync::{Arc, Weak, atomic::Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use synra_protocol::{DeviceId, RequestId};
use synra_store::sqlite::now_ms;

use super::plugins::PageApproval;
use super::{Host, State, plugins::PluginKey};

/// Only the native UI can own a plan. Neither a guest nor an event can confirm it.
pub struct PluginSyncPlan {
    review: crate::outgoing::Review,
    page: Option<PageApproval>,
    state: Weak<State>,
    key: PluginKey,
    version: String,
    target: DeviceId,
    name: String,
    paired_at: i64,
    address: SocketAddr,
    ticket: Option<RequestId>,
    expires: Instant,
}

impl Host {
    /// Resolve an opaque missing result from one guest action. Called off the UI thread.
    pub fn plan_plugin_sync(&self, key: PluginKey, ticket: RequestId) -> Result<PluginSyncPlan> {
        self.sync_state()?.plan_for_receipt(key, ticket)
    }

    /// An explicit device selection in the host's own plugin manager.
    pub fn plan_sync_to(&self, key: PluginKey, peer: DeviceId) -> Result<PluginSyncPlan> {
        let plan = self.sync_state()?.plan(key, peer, None)?;
        plan.ensure_missing()?;
        Ok(plan)
    }

    fn sync_state(&self) -> Result<Arc<State>> {
        Ok(self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone())
    }
}

impl State {
    pub(super) fn plan_for_receipt(
        self: &Arc<Self>,
        key: PluginKey,
        ticket: RequestId,
    ) -> Result<PluginSyncPlan> {
        let (peer, expires) = self
            .events
            .missing_peer_until(&key.id, ticket)
            .map_err(|_| anyhow::anyhow!("对端检查已失效，请重新检查"))?;
        let mut plan = self.plan(key, peer, Some(ticket))?;
        plan.expires = expires;
        Ok(plan)
    }

    fn plan(
        self: &Arc<Self>,
        key: PluginKey,
        target: DeviceId,
        ticket: Option<RequestId>,
    ) -> Result<PluginSyncPlan> {
        let version = self
            .library
            .lock()
            .installed
            .iter()
            .find(|p| p.key == key && p.active)
            .context("请选择正在运行的插件")?
            .version
            .clone();
        let peer = self
            .db
            .lock()
            .paired_device(&target.to_string())?
            .filter(|row| !row.blocked)
            .context("设备未配对或已屏蔽")?;
        let address = self
            .kernel
            .lock()
            .recent_address(target, now_ms())
            .context("目标设备离线")?;
        ensure!(
            self.syncing
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "请先处理当前插件同步"
        );
        let plan = PluginSyncPlan {
            review: Default::default(),
            page: None,
            state: Arc::downgrade(self),
            key,
            target,
            name: peer.display_name,
            paired_at: peer.paired_at_ms,
            address,
            version,
            ticket,
            expires: Instant::now() + Duration::from_secs(120),
        };
        plan.validate(self)?;
        Ok(plan)
    }
}

impl PluginSyncPlan {
    pub(super) fn bind_page(mut self, page: PageApproval) -> Self {
        self.page = Some(page);
        self
    }

    pub fn remaining(&self) -> Duration {
        self.expires.saturating_duration_since(Instant::now())
    }

    pub fn key(&self) -> &PluginKey {
        &self.key
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn target(&self) -> DeviceId {
        self.target
    }

    pub fn device_name(&self) -> &str {
        &self.name
    }

    pub fn issue(&self, snapshot: &crate::Snapshot) -> Option<crate::SendIssue> {
        self.review.check(|| {
            if self.remaining().is_zero() {
                return Err(crate::SendIssue::Expired);
            }
            if self.page.as_ref().is_some_and(|page| !page.current()) {
                return Err(crate::SendIssue::SourceChanged);
            }
            snapshot.check_offer(self.target, &self.name, &self.key, Some(&self.version))
        })
    }

    fn validate(&self, state: &State) -> Result<()> {
        ensure!(self.review.valid(), "同步确认已失效");
        ensure!(
            self.page.as_ref().is_none_or(PageApproval::current),
            "插件页面已失效"
        );
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        ensure!(Instant::now() < self.expires, "同步确认已过期");
        if let Some(ticket) = self.ticket {
            ensure!(
                state.events.missing_peer(&self.key.id, ticket).ok() == Some(self.target),
                "对端检查已失效，请重新检查"
            );
        }
        ensure!(
            state.kernel.lock().recent_address(self.target, now_ms()) == Some(self.address),
            "目标设备已离线或地址已变化"
        );
        let db = state.db.lock();
        ensure!(
            db.paired_device(&self.target.to_string())?
                .is_some_and(|row| !row.blocked && row.paired_at_ms == self.paired_at),
            "设备配对已变化"
        );
        ensure!(
            db.plugin_authority(self.key.id.as_str())?
                .is_some_and(|p| p.enabled && p.trusted && p.revision == self.key.revision),
            "插件状态已变化"
        );
        Ok(())
    }
}

impl Drop for PluginSyncPlan {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            state.syncing.store(false, Ordering::Release);
        }
    }
}
