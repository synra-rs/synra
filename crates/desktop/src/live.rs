use std::sync::Arc;

use gpui::{Context, Task, px};
use synra_host::{DeviceCard, Host, PairingAction, Snapshot};

use crate::{Source, workspace::Workspace};

#[derive(Default)]
pub(super) struct Live {
    pub snapshot: Option<Arc<Snapshot>>,
    pub starting: bool,
    pub confirm: Option<PairingAction>,
    subscription: Option<Task<()>>,
    command: Option<Task<()>>,
}

impl Workspace {
    pub(super) fn refresh_live(&mut self, cx: &mut Context<Self>) {
        let Source::Live(config, slot) = self.source.clone() else {
            return;
        };
        if self.live.starting {
            return;
        }
        if slot.get().is_some() {
            self.host_command(None, cx);
            return;
        }
        self.live.starting = true;
        self.error = None;
        let worker = cx
            .background_executor()
            .spawn(async move { Host::start(config) });
        self.live.subscription = Some(cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let updates = weak.update(cx, |this, cx| {
                this.live.starting = false;
                cx.notify();
                match result {
                    Ok(host) => {
                        let updates = host.subscribe();
                        if slot.set(host).is_err() {
                            this.error = Some("宿主已启动".into());
                            return None;
                        }
                        Some(updates)
                    }
                    Err(error) => {
                        this.error = Some(format!("{error:#}"));
                        None
                    }
                }
            });
            let Ok(Some(updates)) = updates else { return };
            while let Ok(snapshot) = updates.recv().await {
                if weak
                    .update(cx, |this, cx| {
                        if let Some(old) = &this.live.snapshot {
                            if snapshot.epoch == old.epoch && snapshot.revision <= old.revision {
                                return;
                            }
                            if old.pairing != snapshot.pairing {
                                this.live.confirm = None;
                            }
                        }
                        this.replace_devices(snapshot.devices.clone());
                        this.live.snapshot = Some(snapshot);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn host_command(&mut self, action: Option<PairingAction>, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.live.command.is_some() {
            return;
        }
        self.live.confirm = None;
        self.error = None;
        let slot = slot.clone();
        let worker = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| anyhow::anyhow!("宿主尚未启动"))?;
            match action {
                Some(action) => host.pairing(action),
                None => host.scan(),
            }
        });
        self.live.command = Some(cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.command = None;
                this.error = result.err().map(|error| format!("{error:#}"));
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn replace_devices(&mut self, rows: Arc<[DeviceCard]>) {
        if self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.devices, &rows))
        {
            return;
        }
        let handle = self.scroll.0.borrow().base_handle.clone();
        let mut offset = handle.offset();
        let old_top = (-f32::from(offset.y) / crate::screen::ROW_HEIGHT).max(0.) as usize;
        let anchor = self.devices.at(old_top).map(|d| d.device_id);
        self.devices.replace(rows);
        if let Some(index) = anchor.and_then(|id| self.devices.index_of(id))
            && index != old_top
        {
            offset.y += px((old_top as f32 - index as f32) * crate::screen::ROW_HEIGHT);
            handle.set_offset(offset);
        }
        self.copied = None;
    }
}
