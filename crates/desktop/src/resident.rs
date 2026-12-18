#[cfg(feature = "smoke")]
mod checks;
mod instance;
mod integrations;
pub(crate) mod login;
mod native;
pub(crate) mod receipts;
mod signals;
mod window;

use std::{cell::Cell, rc::Rc};

use anyhow::Result;
use async_channel::Receiver;
use gpui::{AsyncApp, WindowHandle, prelude::*};
use synra_host::HostConfig;

use crate::{Source, Workspace, live::HostSlot};
use instance::Instance;
use integrations::Integrations;
use signals::{Signals, Wake};

pub struct Controls {
    pub signals: Signals,
    desktop: std::rc::Weak<Desktop>,
    pub(crate) tray: bool,
    pub(crate) shortcut: bool,
}

pub struct Resident {
    signals: Signals,
    requests: Receiver<Wake>,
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
        let conflict = checks::exit::prepare()?;
        let entries = Integrations::new(
            self.instance.tray_id,
            self.signals.clone(),
            cx.update(|cx| crate::language::language(cx)),
        );
        #[cfg(feature = "smoke")]
        let ready = checks::exit::tray(&entries);
        #[cfg(not(feature = "smoke"))]
        let ready = entries.rebuild();
        if let Err(error) = &ready {
            eprintln!("synra: 托盘不可用 {error:#}");
        }
        let desktop = Rc::new(Desktop {
            signals: self.signals.clone(),
            entries,
            #[cfg(feature = "smoke")]
            conflict,
            resident: Cell::new(ready.is_ok()),
            focus: !smoke,
        });
        cx.update(|cx| desktop.set_mode(ready.is_ok(), cx));
        let weak = Rc::downgrade(&desktop);
        let _language = cx.update(|cx| {
            cx.observe_global::<crate::language::Current>(move |cx| {
                if let Some(desktop) = weak.upgrade()
                    && let Err(error) = desktop.entries.set_language(crate::language::language(cx))
                {
                    eprintln!("synra: tray menu: {error:#}");
                }
            })
        });
        let outcome = self.windows(&desktop, source.clone(), smoke, cx).await;
        let stopped = self.stop(source, cx).await;
        outcome.and(stopped)
    }

    async fn stop(self, source: Source, cx: &mut AsyncApp) -> Result<()> {
        self.signals.quit();
        // Disconnect before releasing the profile. A new instance must not
        // be able to consume the old waiter's stop signal.
        drop(self.instance);
        let stop = cx.background_executor().spawn(async move {
            #[cfg(feature = "smoke")]
            checks::exit::delay();
            source.shutdown()
        });
        #[cfg(feature = "smoke")]
        if crate::smoke_exit() {
            return checks::exit::verify(stop, cx).await;
        }
        stop.await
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
        let check = _smoke.then(|| checks::start(desktop, &current, &source, cx));
        while let Ok(wake) = self.requests.recv().await {
            if self.requests.is_closed() {
                break;
            }
            let result = current.get().update(cx, |view, window, cx| {
                view.show_diagnostics(true, cx);
                view.resume_surface(cx);
                view.refresh_open(cx);
                if wake == Wake::Prompt && native::visible(window)? {
                    return Ok(());
                }
                native::show(window, desktop.focus && wake == Wake::Show)
            });
            match result {
                Ok(shown) => shown?,
                Err(_) => {
                    let window = desktop
                        .open(Some(workspace.clone()), source.clone(), cx)
                        .await?;
                    current.set(window);
                    workspace.update(cx, |view, cx| view.refresh_open(cx));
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
    #[cfg(feature = "smoke")]
    conflict: Option<global_hotkey::GlobalHotKeyManager>,
    resident: Cell<bool>,
    focus: bool,
}

type Main = WindowHandle<Workspace>;
