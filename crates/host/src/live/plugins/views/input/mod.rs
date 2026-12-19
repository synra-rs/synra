//! A plugin press proposes a connection. Only the current host-rendered surface
//! can start it. Closing the lease never waits for a Wasm call or queue space.
mod dispatch;
mod import;
mod policy;
mod timing;

use super::{Command, PluginKey, PluginPage, Signal};
use crate::{
    DeviceId, PointerPhase, SessionId,
    live::State,
    surface::{Reason, Stop},
    view::Component,
};
use anyhow::{Context, Result, ensure};
use async_channel::WeakSender;
use serde_json::{Value, json};
use std::sync::{
    Arc, OnceLock, Weak,
    atomic::{AtomicBool, Ordering},
};
use synra_core::input::Controller;

pub(in crate::live::plugins) use dispatch::Delivery;
pub use dispatch::GesturePad;
pub(in crate::live::plugins) use import::request;
pub(super) use import::{press, with_press};

#[derive(Clone)]
struct Binding {
    publication: Weak<()>,
    node: u32,
    limit: u8,
}

pub(super) struct Control {
    state: Weak<State>,
    lease: Weak<Signal>,
    key: PluginKey,
    visibility: u64,
    view: u64,
    generation: u64,
    target: DeviceId,
    name: String,
    // The guest only receives a local proposal ID. The transport session stays private.
    proposal: SessionId,
    controller: Controller,
    binding: OnceLock<Binding>,
    session: OnceLock<SessionId>,
    capture: OnceLock<Stop>,
    timing: OnceLock<timing::Timing>,
    stopped: AtomicBool,
}

impl Control {
    fn current(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && self
                .lease
                .upgrade()
                .is_some_and(|s| s.current(self.visibility))
            && self
                .binding
                .get()
                .is_some_and(|b| b.publication.upgrade().is_some())
    }

    pub(super) fn stop(&self) {
        if !self.stopped.swap(true, Ordering::AcqRel) {
            self.controller.shutdown();
            if let Some(handle) = self.capture.get() {
                handle.stop(Reason::Cancelled);
            }
        }
    }

    fn send(&self, body: &Value) -> Result<Value> {
        ensure!(self.current(), "触摸区域已关闭");
        let measurement = self.timing.get().map(|t| (t, t.request(body)));
        let raw = self
            .controller
            .request(&self.key.id, &body.to_string())
            .map_err(anyhow::Error::msg)?;
        let reply: Value = serde_json::from_str(&raw)?;
        ensure!(self.current(), "触摸区域已关闭");
        if let Some((timing, start)) = measurement {
            timing.reply(start, &reply);
        }
        Ok(reply)
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Signal {
    pub(super) fn stop_input(&self) {
        let previous = self.input.lock().take();
        if let Some(control) = previous {
            control.stop();
        }
    }
}

/// A trusted native confirmation, tied to one immutable publication. Display both
/// the pairing name and the full ID before the user decides to connect.
pub struct GestureOffer {
    control: Arc<Control>,
    commands: WeakSender<Command>,
    binding: Binding,
}

impl PluginPage {
    pub fn gesture_offer(&self, node: u32) -> Result<GestureOffer> {
        let session = self.session().context("插件页面已关闭")?;
        let ticket = session.observe().context("请等待当前操作完成")?;
        let Some(Component::GestureSurface { target, limit }) =
            session.view().and_then(|v| v.component(node))
        else {
            anyhow::bail!("触摸区域不可用")
        };
        let control = self
            .lease
            .input
            .lock()
            .clone()
            .filter(|c| {
                c.target == *target
                    && c.key == self.key
                    && c.generation.checked_add(1) == Some(self.revision)
                    && c.binding.get().is_none()
                    && !c.stopped.load(Ordering::Acquire)
                    && self.lease.current(c.visibility)
            })
            .context("请重新请求控制")?;
        Ok(GestureOffer {
            control,
            commands: self.commands.clone(),
            binding: Binding {
                publication: ticket.0,
                node,
                limit: *limit,
            },
        })
    }
}

impl GestureOffer {
    pub fn target(&self) -> DeviceId {
        self.control.target
    }
    pub fn name(&self) -> &str {
        &self.control.name
    }

    /// Revoke this proposal even while the worker is opening it. Every handle
    /// for the same proposal shares this stop flag, never a newer proposal's.
    pub fn cancel(&self) {
        self.control.stop();
    }

    /// Run on a background worker after a local user decision. The binding
    /// is claimed once across all offers created for this publication.
    pub fn connect(&self) -> Result<GestureConnection> {
        let c = &self.control;
        ensure!(
            !c.stopped.load(Ordering::Acquire) && self.binding.publication.upgrade().is_some(),
            "触摸区域已失效"
        );
        ensure!(c.binding.set(self.binding.clone()).is_ok(), "已经发起控制");
        let connection = GestureConnection {
            control: c.clone(),
            commands: self.commands.clone(),
        };
        let state = c.state.upgrade().context("宿主已退出")?;
        policy::candidate(&state, &c.key, c.target)?;
        let opened = c.send(&json!({"op":"open","target":c.target}))?;
        let session = serde_json::from_value(opened["session"].clone())?;
        ensure!(c.session.set(session).is_ok(), "连接已变化");
        Ok(connection)
    }
}

/// A foreground owner renews the lease. A suspended or dropped owner cannot restart it.
pub struct GestureConnection {
    control: Arc<Control>,
    commands: WeakSender<Command>,
}

impl GestureConnection {
    pub fn stop(&self) {
        self.control.stop();
    }

    /// Call only from the visible page. A stale or denied connection is terminal.
    pub fn renew(&self) -> PointerPhase {
        let c = &self.control;
        let phase = c
            .send(&json!({"op":"status","session":c.session.get()}))
            .ok()
            .and_then(|reply| serde_json::from_value(reply["phase"].clone()).ok())
            .unwrap_or(PointerPhase::Ended);
        if phase == PointerPhase::Ended {
            self.stop();
        }
        phase
    }
}

impl Drop for GestureConnection {
    fn drop(&mut self) {
        self.stop();
    }
}
