//! Host-wide actions and device-specific feedback share one command slot.
use super::{Context, Source, Workspace};
use synra_host::DeviceId;

#[cfg(all(test, feature = "smoke"))]
mod tests;

impl Workspace {
    pub(crate) fn host_command(
        &mut self,
        action: impl FnOnce(&synra_host::Host) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.run_command(None, action, cx);
    }

    pub(crate) fn device_command(
        &mut self,
        id: DeviceId,
        action: impl FnOnce(&synra_host::Host) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.run_command(Some(id), action, cx);
    }

    fn run_command(
        &mut self,
        target: Option<DeviceId>,
        action: impl FnOnce(&synra_host::Host) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.live.command.is_some() {
            return;
        }
        let request = match target {
            Some(id) => {
                let Some(request) = self.devices.begin_action(id) else {
                    return;
                };
                Some(request)
            }
            None => None,
        };
        self.error = None;
        let slot = slot.clone();
        let worker = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| anyhow::anyhow!("宿主尚未启动"))?;
            action(host)
        });
        self.live.command = Some(cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.command = None;
                let error = result.err().map(|error| format!("{error:#}"));
                if let Some(request) = request {
                    this.devices.finish_action(request, error);
                } else {
                    this.error = error;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
