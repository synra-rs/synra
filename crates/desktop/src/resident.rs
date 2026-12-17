mod instance;
mod integrations;
mod native;

use std::{cell::Cell, rc::Rc};

use anyhow::Result;
use async_channel::{Receiver, Sender};
use gpui::{App, AsyncApp, Entity, Focusable, QuitMode, Window, WindowHandle, prelude::*};
use synra_host::HostConfig;

use crate::{Source, Workspace, live::HostSlot};
use instance::Instance;
use integrations::Integrations;

/// A single pending show is enough. Closing the channel is a sticky quit,
/// observable even when a show is already queued.
#[derive(Clone)]
pub struct Signals(Sender<()>);

impl Signals {
    fn new() -> (Self, Receiver<()>) {
        let (tx, rx) = async_channel::bounded(1);
        (Self(tx), rx)
    }

    fn show(&self) {
        let _ = self.0.try_send(());
    }

    pub fn quit(&self) {
        self.0.close();
    }

    pub fn stopping(&self) -> bool {
        self.0.is_closed()
    }
}

pub struct Controls {
    pub signals: Signals,
    pub hint: &'static str,
}

pub struct Resident {
    signals: Signals,
    requests: Receiver<()>,
    instance: Instance,
}

impl Resident {
    pub fn claim(config: &HostConfig, slot: &HostSlot) -> Result<Option<Self>> {
        let (signals, requests) = Signals::new();
        let Some(instance) = Instance::claim(config, slot, signals.clone())? else {
            return Ok(None);
        };
        Ok(Some(Self {
            signals,
            requests,
            instance,
        }))
    }

    pub async fn run(self, source: Source, smoke: bool, cx: &mut AsyncApp) -> Result<()> {
        #[cfg(feature = "smoke")]
        let _conflict = crate::smoke_exit()
            .then(checks::occupy_shortcut)
            .transpose()?;
        let entries = Integrations::new(self.signals.clone());
        let ready = if crate::smoke_exit() {
            Err(anyhow::anyhow!("模拟托盘故障"))
        } else {
            entries.rebuild()
        };
        if let Err(error) = &ready {
            eprintln!("synra: 托盘不可用 {error:#}");
        }
        let desktop = Rc::new(Desktop {
            signals: self.signals.clone(),
            entries,
            resident: Cell::new(ready.is_ok()),
            focus: !smoke,
        });
        cx.update(|cx| desktop.set_mode(ready.is_ok(), cx));
        let outcome = self.windows(&desktop, source.clone(), smoke, cx).await;
        self.signals.quit();
        // Join our event waiter before releasing the profile lease. A new
        // owner must never be able to consume the old waiter's stop signal.
        drop(self.instance);
        let stop = cx.background_executor().spawn(async move {
            #[cfg(feature = "smoke")]
            if crate::smoke_exit() {
                std::thread::sleep(std::time::Duration::from_millis(350));
            }
            source.shutdown()
        });
        #[cfg(feature = "smoke")]
        if crate::smoke_exit() {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(50))
                .await;
            println!("OK: foreground responsive while stopping");
        }
        let stopped = stop.await;
        #[cfg(feature = "smoke")]
        if crate::smoke_exit() && stopped.is_ok() {
            println!("OK: host stopped before GPUI quit");
        }
        outcome.and(stopped)
    }

    async fn windows(
        &self,
        desktop: &Rc<Desktop>,
        source: Source,
        _smoke: bool,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        let first = desktop.open(None, source.clone(), cx).await?;
        let workspace = first.update(cx, |_, _, cx| cx.entity())?;
        let current = Rc::new(Cell::new(first));
        #[cfg(feature = "smoke")]
        let check = _smoke.then(|| {
            let desktop = desktop.clone();
            let current = current.clone();
            let source = source.clone();
            cx.spawn(async move |cx| {
                let result = if crate::smoke_exit() {
                    checks::close_request(&desktop, first, cx).await
                } else {
                    checks::run(&desktop, &current, source, cx).await
                };
                desktop.signals.quit();
                result
            })
        });
        while self.requests.recv().await.is_ok() && !self.requests.is_closed() {
            let result = current
                .get()
                .update(cx, |_, window, _| native::show(window, desktop.focus));
            match result {
                Ok(shown) => shown?,
                Err(_) => {
                    let window = desktop
                        .open(Some(workspace.clone()), source.clone(), cx)
                        .await?;
                    current.set(window);
                }
            }
        }
        workspace.update(cx, |_, cx| cx.notify());
        #[cfg(feature = "smoke")]
        if let Some(check) = check {
            check.await?;
        }
        Ok(())
    }
}

struct Desktop {
    signals: Signals,
    entries: Integrations,
    resident: Cell<bool>,
    focus: bool,
}

type Main = WindowHandle<Workspace>;

impl Desktop {
    fn set_mode(&self, enabled: bool, cx: &mut App) {
        self.resident.set(enabled);
        cx.set_quit_mode(if enabled {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        });
    }

    fn controls(&self) -> Controls {
        let hint = match (self.resident.get(), self.entries.shortcut_enabled()) {
            (true, true) => "关闭后留在托盘 · Ctrl + Shift + Space 唤醒",
            (true, false) => "关闭后留在托盘 · 全局快捷键注册失败",
            (false, true) => "托盘不可用 · 关闭窗口将退出",
            (false, false) => "托盘与全局快捷键不可用 · 关窗退出",
        };
        Controls {
            signals: self.signals.clone(),
            hint,
        }
    }

    fn close(&self, window: &Window, cx: &mut App) {
        if self.signals.stopping() {
            return;
        }
        if !self.resident.get() {
            self.signals.quit();
            return;
        }
        if self.entries.available() && native::hide(window).is_ok() {
            return;
        }
        // A vanished tray must never strand a hidden window. Keep this one
        // visible and tell the user how the next close will behave.
        self.entries.clear();
        self.set_mode(false, cx);
        if let Some(Some(root)) = window.root::<Workspace>() {
            root.update(cx, |view, cx| {
                view.controls = Some(self.controls());
                cx.notify();
            });
        }
    }

    async fn open(
        self: &Rc<Self>,
        workspace: Option<Entity<Workspace>>,
        source: Source,
        cx: &mut AsyncApp,
    ) -> Result<Main> {
        let options = cx.update(|cx| crate::settings(!self.focus, cx));
        let weak = Rc::downgrade(self);
        let controls = self.controls();
        let handle = cx
            .open_window(options, move |window, cx| {
                window.on_window_should_close(cx, move |window, cx| {
                    if let Some(desktop) = weak.upgrade() {
                        desktop.close(window, cx);
                    }
                    false
                });
                if let Some(workspace) = workspace {
                    workspace.read(cx).field.focus_handle(cx).focus(window, cx);
                    workspace
                } else {
                    cx.new(|cx| {
                        let mut view = Workspace::new(source, window, cx);
                        view.controls = Some(controls);
                        view
                    })
                }
            })
            .await?;
        if self.focus {
            cx.update(|cx| cx.activate(true));
        }
        Ok(handle)
    }
}

#[cfg(feature = "smoke")]
mod checks;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_of_show_requests_cannot_delay_or_undo_quit() {
        let (signals, queue) = Signals::new();
        for _ in 0..10_000 {
            signals.show();
        }
        assert_eq!(queue.len(), 1);
        signals.quit();
        signals.show();
        signals.quit();
        assert!(queue.is_closed());
        queue.try_recv().unwrap();
        assert!(queue.try_recv().unwrap_err().is_closed());
    }
}
