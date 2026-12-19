//! At most one outstanding call per capture. The queue lives on the capture side,
//! never in the view tree. Cancellation closes the reader even if Wasm is busy.
use super::{Command, Control, GestureConnection, import};
use crate::live::plugins::Manager;
use crate::surface::{Capture, Change, Contact, Geometry, Reader, Reason, Stop};
use anyhow::{Context, Result, ensure};
use async_channel::{Sender, WeakSender};
use parking_lot::Mutex;
use std::sync::Arc;
use synra_plugin_api::gestures::Batch;
use synra_plugin_host::{CallOutcome, Work};

pub(crate) struct Delivery {
    control: Arc<Control>,
    batch: Batch,
    reply: Sender<Result<Option<u64>>>,
}

impl Delivery {
    pub(in crate::live::plugins) fn run(self, manager: &Manager) {
        let c = &self.control;
        let start = c.timing.get().map(|t| (t, t.now()));
        let result = import::sample(c, || {
            manager.call_guest(&c.key.id, &Work::Gestures(self.batch), || c.current())
        })
        .and_then(|outcome| match outcome {
            CallOutcome::HoldUntil(deadline) if c.current() => Ok(deadline),
            _ => anyhow::bail!("手势处理失败"),
        });
        if let Some((timing, start)) = start {
            timing.guest(start);
        }
        if result.is_err() || self.reply.is_closed() {
            c.stop();
        }
        let _ = self.reply.try_send(result);
    }
}

pub struct GesturePad {
    control: Arc<Control>,
    commands: WeakSender<Command>,
    capture: Mutex<Capture>,
    reader: Mutex<Option<Reader>>,
    stop: Stop,
}

impl GestureConnection {
    /// Start only after an affirmative response, with actual platform bounds.
    pub fn capture(&self, geometry: Geometry) -> Result<GesturePad> {
        let c = &self.control;
        ensure!(self.renew() == crate::PointerPhase::Active, "正在连接电脑");
        let weak = Arc::downgrade(c);
        let limit = c.binding.get().context("未绑定触摸区域")?.limit;
        ensure!(c.capture.get().is_none(), "触摸区域已启动");
        let (capture, reader) = Capture::new(geometry, usize::from(limit), move |_| {
            if let Some(control) = weak.upgrade() {
                control.stop();
            }
        })
        .map_err(|_| anyhow::anyhow!("触摸区域尺寸无效"))?;
        let stop = capture.handle();
        ensure!(
            c.capture.set(stop.clone()).is_ok() && c.current(),
            "触摸区域已失效"
        );
        Ok(GesturePad {
            control: c.clone(),
            commands: self.commands.clone(),
            capture: Mutex::new(capture),
            reader: Mutex::new(Some(reader)),
            stop,
        })
    }
}

impl GesturePad {
    /// Called by the platform input thread. No guest, database or socket work here.
    pub fn input(
        &self,
        time_us: u64,
        geometry: Geometry,
        change: Change,
        points: &[Contact],
    ) -> Result<(), Reason> {
        self.capture.lock().input(time_us, geometry, change, points)
    }
    pub fn tick(&self, now_us: u64) -> Result<(), Reason> {
        self.capture.lock().tick(now_us)
    }
    pub fn needs_frame(&self) -> bool {
        self.capture.lock().needs_frame()
    }
    pub fn deadline(&self) -> Option<u64> {
        self.capture.lock().deadline()
    }
    pub fn cancel(&self) {
        self.stop.stop(Reason::Cancelled);
    }

    /// One foreground consumer awaits this, then updates its one-shot timer.
    /// Dropping the in-flight future drops the reader and invalidates the generation.
    pub async fn dispatch(&self) -> Result<()> {
        let mut reader = self.reader.lock().take().context("触摸区域已在处理")?;
        let batch = reader.next_batch().await.context("触摸区域已关闭")?;
        let c = &self.control;
        let binding = c.binding.get().context("未绑定触摸区域")?;
        let batch = batch
            .into_guest(c.view, c.generation, binding.node)
            .map_err(|_| anyhow::anyhow!("无效触摸数据"))?;
        if let Some(timing) = c.timing.get() {
            timing.received(batch.samples());
        }
        let last = batch.samples().last().context("缺少触摸数据")?.id;
        let (reply, wait) = async_channel::bounded(1);
        self.commands
            .upgrade()
            .context("插件已停止")?
            .try_send(Command::Samples(Delivery {
                control: c.clone(),
                batch,
                reply,
            }))
            .map_err(|_| anyhow::anyhow!("插件服务忙"))?;
        let deadline = wait.recv().await.context("插件已停止")??;
        ensure!(c.current(), "触摸区域已关闭");
        self.capture.lock().arm(last, deadline);
        *self.reader.lock() = Some(reader);
        Ok(())
    }
}

impl Drop for GesturePad {
    fn drop(&mut self) {
        self.cancel();
    }
}
