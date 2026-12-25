//! The UI owns the lease. The worker owns the guest, the current tree and event ordering.
mod activation;
mod clipboard;
pub(in crate::live::plugins) use clipboard::{access as clipboard_access, sent as clipboard_sent};
mod file;
mod input;
mod platform_file;
pub(super) use input::{Delivery, request as input_request};
pub use input::{GestureConnection, GestureOffer, GesturePad};
pub use platform_file::FileAction;
pub(in crate::live) use platform_file::queue_file_action;
pub(super) mod pull;
mod signals;
mod sync;
mod worker;

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use async_channel::{Sender, WeakSender};

use super::{Command, Host, PluginKey};
use crate::{ReadTicket, ViewSession, view::View};

use crate::PluginSyncPlan;
pub use file::{FileChoice, FileDialog, FileRequest};
pub use signals::PageChanges;
use signals::Signal;
pub(in crate::live) use signals::ViewSignals;
pub(in crate::live) use sync::PageApproval;
pub(super) use sync::record_probe;
pub(crate) use worker::Page;

type Lease = Arc<Signal>;

struct Frame {
    file_action: Option<platform_file::Intent>,
    sync: Option<Box<PluginSyncPlan>>,
    revision: u64,
    view: Arc<View>,
}

enum Gesture {
    Press,
    File(Box<crate::live::attachments::Selection>),
    Submit(String),
}

enum Operation {
    Open,
    Read,
    Activate {
        revision: u64,
        node: u32,
        gesture: Gesture,
    },
}

pub(crate) struct Request {
    generation: u64,
    key: PluginKey,
    lease: Lease,
    operation: Operation,
    reply: Sender<Result<Frame>>,
}

/// One foreground surface. Dropping it immediately cancels queued work.
pub struct PluginPage {
    shared_file: Option<String>,
    file_action: Option<platform_file::Intent>,
    changes: Option<PageChanges>,
    state: std::sync::Weak<super::State>,
    picking: Option<Arc<()>>,
    key: PluginKey,
    lease: Lease,
    commands: WeakSender<Command>,
    revision: u64,
    session: ViewSession,
}

/// Returned asynchronously. Only the initiating page and read can publish this result.
pub struct PageUpdate {
    ticket: ReadTicket,
    passive: bool,
    result: Result<Frame>,
}

impl Host {
    pub async fn open_plugin_page(&self, key: PluginKey) -> Result<PluginPage> {
        let (commands, state) = {
            let running = self.running.lock();
            let live = running.as_ref().context("宿主已停止")?;
            (live.commands.downgrade(), Arc::downgrade(&live.state))
        };
        let (lease, changes) = Signal::new();
        let shared_file = self
            .snapshot()
            .plugins
            .find_by_id(key.id.as_str())
            .filter(|card| card.key == key && card.active)
            .and_then(|card| card.navigation.shared_file.clone());
        let mut page = PluginPage {
            shared_file,
            file_action: None,
            changes: Some(changes),
            state,
            picking: None,
            key,
            lease,
            commands,
            revision: 0,
            session: ViewSession::default(),
        };
        let update = page.submit(Operation::Open)?.await;
        ensure!(page.apply(update)?.is_none(), "打开页面时不允许发起同步");
        Ok(page)
    }
}

impl PluginPage {
    pub fn shared_file_binding(&self) -> Option<&str> {
        self.shared_file.as_deref()
    }

    pub fn key(&self) -> &PluginKey {
        &self.key
    }

    pub fn session(&self) -> Option<&ViewSession> {
        self.lease.active().then_some(&self.session)
    }

    /// One consumer per page. Closing the page wakes a waiting consumer.
    pub fn take_changes(&mut self) -> Option<PageChanges> {
        self.changes.take()
    }

    /// Resume a deferred background update using the same bounded wakeup.
    pub fn request_refresh(&self) {
        self.lease.dirty();
    }

    /// Hiding a window drops presentation capabilities, not the running guest.
    pub fn suspend(&mut self) {
        self.lease.set_suspended(true);
        self.session.revoke();
        self.picking = None;
    }

    pub fn suspended(&self) -> bool {
        self.lease.suspended()
    }

    /// Also resumes a suspended page. Only the new authorized read can restore controls.
    pub fn refresh(&mut self) -> Result<impl Future<Output = PageUpdate> + use<>> {
        self.lease.set_suspended(false);
        self.submit(Operation::Read)
    }

    /// A single observer can reread without changing focus or cancelling a file choice.
    pub fn observe(&self) -> Result<impl Future<Output = PageUpdate> + use<>> {
        let ticket = self
            .session()
            .and_then(ViewSession::observe)
            .context("页面交互尚未完成")?;
        self.queue(Operation::Read, ticket, true)
    }

    fn submit(&mut self, operation: Operation) -> Result<impl Future<Output = PageUpdate> + use<>> {
        ensure!(self.session().is_some(), "插件页面已失效");
        self.picking = None;
        self.lease.stop_input();
        let ticket = self.session.begin_read();
        self.queue(operation, ticket, false)
    }

    fn queue(
        &self,
        operation: Operation,
        ticket: ReadTicket,
        passive: bool,
    ) -> Result<impl Future<Output = PageUpdate> + use<>> {
        let (reply, wait) = async_channel::bounded(1);
        self.commands
            .upgrade()
            .context("宿主已停止")?
            .try_send(Command::View(Request {
                generation: self.lease.generation(),
                key: self.key.clone(),
                lease: self.lease.clone(),
                operation,
                reply,
            }))
            .map_err(|_| anyhow::anyhow!("插件服务繁忙或已停止"))?;
        Ok(async move {
            PageUpdate {
                ticket,
                passive,
                result: wait
                    .recv()
                    .await
                    .context("插件服务已停止")
                    .and_then(|reply| reply),
            }
        })
    }

    /// Only a successful foreground gesture may replace the guest with a confirmation.
    pub fn apply(&mut self, update: PageUpdate) -> Result<Option<PluginSyncPlan>> {
        self.publish(update).map(|(_, plan)| plan)
    }

    /// False leaves the current publication and its controls intact.
    pub fn apply_change(&mut self, update: PageUpdate) -> Result<bool> {
        ensure!(update.passive, "需要后台页面读取");
        self.publish(update).map(|(changed, _)| changed)
    }

    fn publish(&mut self, update: PageUpdate) -> Result<(bool, Option<PluginSyncPlan>)> {
        let ticket = if update.passive {
            if !self.session.current(&update.ticket) {
                return Ok((false, None));
            }
            if update
                .result
                .as_ref()
                .is_ok_and(|frame| frame.revision == self.revision)
                && self.lease.active()
            {
                return Ok((false, None));
            }
            self.lease.stop_input();
            self.session.begin_read()
        } else {
            update.ticket
        };
        let frame = update.result?;
        ensure!(self.session().is_some(), "插件页面已失效");
        let plan = frame
            .sync
            .map(|plan| plan.bind_page(PageApproval::new(self, &ticket)));
        self.session
            .publish_shared(ticket, Ok(frame.view))
            .map_err(|_| anyhow::anyhow!("页面响应已过期"))?;
        self.file_action = frame.file_action;
        self.revision = frame.revision;
        Ok((true, plan))
    }
}

impl Drop for PluginPage {
    fn drop(&mut self) {
        self.lease.close();
        if let Some(commands) = self.commands.upgrade() {
            // A full queue already guarantees a sweep before the next command.
            let _ = commands.try_send(Command::Sweep);
        }
    }
}
