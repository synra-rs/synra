//! The UI owns the lease. The worker owns the guest, the current tree and event ordering.
mod file;
mod worker;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, ensure};
use async_channel::{Sender, WeakSender};

use super::{Command, Host, PluginKey};
use crate::{Activation, ReadTicket, ViewSession, view::View};

pub use file::{FileChoice, FileDialog, FileRequest};
pub(crate) use worker::Page;

type Lease = Arc<AtomicBool>;

struct Frame {
    revision: u64,
    view: Arc<View>,
}

enum Operation {
    Open,
    Read,
    Activate {
        revision: u64,
        node: u32,
        file: Option<Box<crate::live::attachments::Selection>>,
    },
}

pub(crate) struct Request {
    key: PluginKey,
    lease: Lease,
    operation: Operation,
    reply: Sender<Result<Frame>>,
}

/// One foreground surface. Dropping it immediately cancels queued work.
pub struct PluginPage {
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
    result: Result<Frame>,
}

impl Host {
    pub async fn open_plugin_page(&self, key: PluginKey) -> Result<PluginPage> {
        let (commands, state) = {
            let running = self.running.lock();
            let live = running.as_ref().context("宿主已停止")?;
            (live.commands.downgrade(), Arc::downgrade(&live.state))
        };
        let mut page = PluginPage {
            state,
            picking: None,
            key,
            lease: Arc::new(AtomicBool::new(true)),
            commands,
            revision: 0,
            session: ViewSession::default(),
        };
        let update = page.submit(Operation::Open)?.await;
        page.apply(update)?;
        Ok(page)
    }
}

impl PluginPage {
    pub fn key(&self) -> &PluginKey {
        &self.key
    }

    pub fn session(&self) -> Option<&ViewSession> {
        self.lease.load(Ordering::Acquire).then_some(&self.session)
    }

    /// Freeze the current controls before queueing. The worker looks up the binding again.
    pub fn activate(
        &mut self,
        event: &Activation,
    ) -> Result<impl Future<Output = PageUpdate> + use<>> {
        ensure!(self.file_target(event).is_none(), "请先选择文件");
        self.session.take_activation(event).context("按钮已失效")?;
        self.submit(Operation::Activate {
            revision: self.revision,
            node: event.node(),
            file: None,
        })
    }

    pub fn refresh(&mut self) -> Result<impl Future<Output = PageUpdate> + use<>> {
        self.submit(Operation::Read)
    }

    fn submit(&mut self, operation: Operation) -> Result<impl Future<Output = PageUpdate> + use<>> {
        ensure!(self.session().is_some(), "插件页面已失效");
        self.picking = None;
        let (reply, wait) = async_channel::bounded(1);
        let ticket = self.session.begin_read();
        self.commands
            .upgrade()
            .context("宿主已停止")?
            .try_send(Command::View(Request {
                key: self.key.clone(),
                lease: self.lease.clone(),
                operation,
                reply,
            }))
            .map_err(|_| anyhow::anyhow!("插件服务繁忙或已停止"))?;
        Ok(async move {
            PageUpdate {
                ticket,
                result: wait
                    .recv()
                    .await
                    .context("插件服务已停止")
                    .and_then(|reply| reply),
            }
        })
    }

    pub fn apply(&mut self, update: PageUpdate) -> Result<()> {
        let frame = update.result?;
        ensure!(self.session().is_some(), "插件页面已失效");
        self.session
            .publish_shared(update.ticket, Ok(frame.view))
            .map_err(|_| anyhow::anyhow!("页面响应已过期"))?;
        self.revision = frame.revision;
        Ok(())
    }
}

impl Drop for PluginPage {
    fn drop(&mut self) {
        self.lease.store(false, Ordering::Release);
        if let Some(commands) = self.commands.upgrade() {
            // A full queue already guarantees a sweep before the next command.
            let _ = commands.try_send(Command::Sweep);
        }
    }
}
