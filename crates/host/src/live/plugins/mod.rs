//! The plugin worker owns the Wasm engine, review and instance set. Never
//! compile or invoke a guest under the profile, discovery or projection locks.
mod access;
mod catalog;
mod management;
mod packages;
mod publishers;
mod runtime;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use synra_core::{dispatch::PluginSet, install::ReviewedPackage};
use synra_protocol::{PluginId, RequestId};
use synra_store::SynraDb;

use super::{Host, State};
pub use catalog::{
    Capability, CapabilityKind, PackageReview, PluginCard, PluginKey, PluginLibrary,
};
pub use publishers::{KeyDecision, SigningKey};

#[derive(Clone, Debug)]
pub enum PluginAction {
    Review(PathBuf),
    Install(RequestId),
    Discard(RequestId),
    Consent(PluginKey, Vec<String>),
    Revoke(PluginKey),
    Enable(PluginKey),
    Disable(PluginKey),
    Remove(PluginKey),
    Publisher(PluginKey, SigningKey, KeyDecision),
    Refresh,
}

pub(crate) struct Command {
    action: PluginAction,
    result: Sender<Result<()>>,
}

impl Host {
    /// Call from a background task. A bounded queue orders changes with
    /// respect to activation, and an obsolete revision cannot affect a reinstall.
    pub fn manage_plugin(&self, action: PluginAction) -> Result<()> {
        let (result, wait) = async_channel::bounded(1);
        {
            let running = self.running.lock();
            let live = running.as_ref().context("宿主已停止")?;
            ensure!(!live.state.stop.is_cancelled(), "宿主正在停止");
            live.commands
                .try_send(Command { action, result })
                .map_err(|_| anyhow::anyhow!("插件服务繁忙或已停止"))?;
        }
        wait.recv_blocking().context("插件服务已停止")?
    }
}

struct Manager {
    db: SynraDb,
    root: PathBuf,
    runtime: Option<PluginSet>,
    pending: Option<(PackageReview, ReviewedPackage)>,
    failures: HashMap<PluginId, String>,
}

pub(super) fn run(state: &Arc<State>, requests: &Receiver<Command>) {
    let mut manager = match Manager::open(state) {
        Ok(manager) => manager,
        Err(error) => {
            publish(state, Err(error));
            return;
        }
    };
    publish(state, manager.catalog());
    while let Ok(command) = requests.recv_blocking() {
        if state.stop.is_cancelled() {
            break;
        }
        let outcome = manager.apply(state, command.action);
        publish(state, manager.catalog());
        let _ = command.result.try_send(outcome);
    }
    manager.shutdown();
}

fn publish(state: &State, snapshot: Result<PluginLibrary>) {
    let snapshot = snapshot.unwrap_or_else(|error| PluginLibrary {
        error: Some(format!("{error:#}")),
        ..Default::default()
    });
    *state.library.lock() = Arc::new(snapshot);
    let _ = state.dirty.try_send(());
}
