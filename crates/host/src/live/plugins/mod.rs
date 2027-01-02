//! The plugin worker owns lifecycle changes. Core serializes guest callbacks
//! with management operations on the same instance. Never
//! compile or invoke a guest under the profile, discovery or projection locks.
mod access;
mod audit;
pub use audit::{ActivityBookmark, AuditOutcome, AuditRow, MAX_AUDIT_DAYS, PluginActivity};
mod capabilities;
pub use capabilities::{Capability, CapabilityKind};
mod catalog;
#[cfg(test)]
mod catalog_timing;
#[cfg(feature = "registry")]
mod check;
#[cfg(feature = "registry")]
mod discovery;
#[cfg(feature = "registry")]
mod download;
#[cfg(feature = "registry")]
mod scheduled;
#[cfg(feature = "registry")]
pub use discovery::{Discovery, Listing};
#[cfg(feature = "registry")]
pub use download::DownloadTicket;
mod events;
mod favorites;
mod gestures;
mod invoke;
pub(super) use gestures::Gestures;
mod maintenance;
mod management;
pub use management::InstalledInactive;
mod navigation;
pub use navigation::{ActionIcon, Navigation, Shortcut};
mod packages;
mod publishers;
mod renderer;
mod review;
mod runtime;
mod status;
mod updates;
pub use synra_plugin_api::update::UpdatePolicy;
pub use updates::{UpdateSources, UpdateStatus};
mod views;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use synra_core::{dispatch::PluginSet, install::ReviewedPackage};
use synra_protocol::{PluginId, RequestId};
use synra_store::SynraDb;

use super::{Host, State};
pub(super) use access::permits;
pub use catalog::{PackageReview, PluginCard, PluginKey, PluginLibrary};
pub(super) use events::{Outgoing, send_events};
pub use events::{SendDecision, SendReport};
pub use publishers::{KeyDecision, SigningKey};
pub use views::FileAction;
pub(super) use views::ViewSignals;
pub use views::{
    FileChoice, FileDialog, FileRequest, GestureConnection, GestureOffer, GesturePad, PageChanges,
    PageUpdate, PluginPage,
};
pub(super) use views::{PageApproval, queue_file_action};

// Never derive the controller role from the package or a peer message.
const HOST_KIND: &str = if cfg!(any(target_os = "android", target_os = "ios")) {
    "mobile"
} else {
    "desktop"
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginAction {
    Review(PathBuf),
    ReviewReceived(RequestId),
    /// Store only, without granting access (headless provisioning).
    Install(RequestId),
    /// The operator approved this exact review and all available requests.
    InstallAndEnable(RequestId),
    ConsentAndEnable(PluginKey, Vec<String>),
    Discard(RequestId),
    Consent(PluginKey, Vec<String>),
    Revoke(PluginKey),
    Enable(PluginKey),
    /// Replace the enabled instance from its current installation and consent.
    Reload(PluginKey),
    Disable(PluginKey),
    Remove(PluginKey),
    Favorite(PluginKey, bool),
    MoveFavorite {
        key: PluginKey,
        earlier: bool,
    },
    AuditRetention {
        baseline: Option<u32>,
        days: u32,
    },
    /// Bind the decision to the entire list of plugins affected by this key.
    Publisher(RequestId, SigningKey, KeyDecision),
    Sources(UpdateSources, UpdateSources),
    Policy(Option<UpdatePolicy>),
    Refresh,
}

pub(super) enum Command {
    Activity(PluginKey, audit::Query, Sender<Result<PluginActivity>>),
    View(views::Request),
    Sweep,
    Reviewed(Result<review::Candidate>, Sender<Result<()>>),
    SyncInstall(RequestId, review::Candidate, Sender<Result<()>>),
    #[cfg(feature = "registry")]
    Checked(
        PluginKey,
        Box<synra_store::PluginUpdateCheck>,
        check::Origin,
        Sender<Result<()>>,
    ),
    #[cfg(feature = "registry")]
    Automatic(Box<scheduled::Replacement>, Sender<Result<()>>),
    Manage(PluginAction, Sender<Result<()>>),
    Invoke(
        PluginKey,
        String,
        serde_json::Value,
        Sender<Result<serde_json::Value>>,
    ),
}

impl Host {
    /// Call from a background task. A bounded queue orders changes with
    /// respect to activation, and an obsolete revision cannot affect a reinstall.
    pub fn manage_plugin(&self, action: PluginAction) -> Result<()> {
        match action {
            PluginAction::Review(path) => {
                return self.prepare_review(|state, db, backend| {
                    review::local(state, db, backend, &path, None)
                });
            }
            PluginAction::ReviewReceived(id) => return self.review_received(id),
            _ => {}
        }
        let (result, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Manage(action, result))?;
        wait.recv_blocking().context("插件服务已停止")?
    }

    fn request_plugin(&self, command: Command) -> Result<()> {
        let running = self.running.lock();
        let live = running.as_ref().context("宿主已停止")?;
        ensure!(!live.state.stop.is_cancelled(), "宿主正在停止");
        live.commands
            .try_send(command)
            .map_err(|_| anyhow::anyhow!("插件服务繁忙或已停止"))
    }
}

struct Manager {
    audit: audit::Trail,
    views: Arc<ViewSignals>,
    pages: HashMap<PluginId, views::Page>,
    next_page: u64,
    db: SynraDb,
    root: PathBuf,
    runtime: Option<Arc<parking_lot::Mutex<PluginSet>>>,
    pending: Option<(PackageReview, ReviewedPackage)>,
    failures: HashMap<PluginId, String>,
    manifests: catalog::ManifestCache,
}

pub(super) fn run(state: &Arc<State>, requests: &Receiver<Command>) {
    let mut manager = match Manager::open(state) {
        Ok(manager) => manager,
        Err(error) => {
            publish(state, Err(error));
            return;
        }
    };
    publish(state, manager.catalog(state.renderer()));
    let mut tick = async_io::Timer::after(maintenance::INTERVAL);
    while let Some(command) = manager.next(state, requests, &mut tick) {
        if state.stop.is_cancelled() {
            break;
        }
        manager.sweep_pages();
        match command {
            Command::Activity(key, query, reply) => {
                let _ = reply.try_send(manager.activity(key, query));
            }
            Command::View(request) => manager.handle_view(request, state),
            Command::Sweep => {}
            Command::SyncInstall(id, candidate, reply) => {
                let result = manager.accept_sync(state, id, candidate);
                state.journal.record(if result.is_ok() {
                    super::Event::PluginChanged
                } else {
                    super::Event::PluginFailed
                });
                publish(state, manager.catalog(state.renderer()));
                let _ = reply.try_send(result);
            }
            Command::Reviewed(candidate, reply) => {
                // Opening the shared runtime also binds remote event delivery.
                // Publish failures too, so stale publisher confirmations expire.
                let result = candidate.and_then(|candidate| {
                    manager.engine(state)?;
                    manager.present_candidate(candidate, state.renderer())
                });
                if result.is_err() {
                    state.journal.record(super::Event::PluginFailed);
                }
                publish(state, manager.catalog(state.renderer()));
                let _ = reply.try_send(result);
            }
            #[cfg(feature = "registry")]
            Command::Checked(key, check, origin, reply) => {
                let result = manager.record_check(state, key, *check, origin);
                let _ = reply.try_send(result);
            }
            #[cfg(feature = "registry")]
            Command::Automatic(candidate, reply) => {
                let result = manager
                    .replace_automatically(state, *candidate)
                    .and_then(|outcome| outcome.report(&state.journal));
                publish(state, manager.catalog(state.renderer()));
                let _ = reply.try_send(result);
            }
            Command::Manage(action, reply) => {
                let changed = !matches!(action, PluginAction::Refresh | PluginAction::Discard(_));
                let outcome = manager.apply(state, action);
                if outcome.is_err() {
                    state.journal.record(super::Event::PluginFailed);
                } else if changed {
                    state.journal.record(super::Event::PluginChanged);
                }
                publish(state, manager.catalog(state.renderer()));
                let _ = reply.try_send(outcome);
            }
            Command::Invoke(key, name, args, reply) => {
                let _ = reply.try_send(manager.invoke(key, &name, &args));
            }
        }
    }
    manager.shutdown();
    manager.audit.flush(&manager.db);
}

fn publish(state: &State, snapshot: Result<PluginLibrary>) {
    if snapshot.is_err() {
        state.journal.record(super::Event::PluginRead);
    }
    let mut snapshot = snapshot.unwrap_or_else(|error| PluginLibrary {
        error: Some(format!("{error:#}")),
        ..Default::default()
    });
    snapshot.project_capabilities(state);
    let mut current = state.library.lock();
    snapshot.revision = current.revision + 1;
    *current = Arc::new(snapshot);
    state.transfers.retire_stale(&current);
    state.approval.discard_if(|request| {
        current
            .find_by_id(request.plugin.id.as_str())
            .is_none_or(|card| !card.active || card.key != request.plugin)
    });
    drop(current);
    state.signals.refresh();
}
