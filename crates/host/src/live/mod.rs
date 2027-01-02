//! One profile, one kernel and one set of workers per application.
mod actions;
mod approval;
mod attachments;
pub mod diagnostics;
use diagnostics::{Event, Journal};
#[cfg(any(test, feature = "test-peer"))]
pub(crate) mod fixture;
mod locale;
pub use locale::{Language, Locale, StartupPreferences};
mod name;
mod network;
mod outbox;
pub(crate) mod plugins;
mod pointer;
mod profile;
mod progress;
mod projection;
mod recovery;
mod revocations;
mod scan;
mod signals;
pub use recovery::Recovery;
#[cfg(any(test, feature = "test-peer"))]
mod simulation;
#[cfg(any(test, feature = "test-peer"))]
pub use simulation::{PointerEvent, PointerProbe};
mod startup;
mod sync;
mod theme;
use theme::Appearance;
pub use theme::Theme;
mod transfers;
mod workers;

use std::{
    fs::File,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use anyhow::Result;
use parking_lot::Mutex;
use synra_core::{DiscoveryService, SharedHost, supervisor::Cancellation};
use synra_store::SynraDb;

pub use actions::{DeviceChange, PairingAction};
pub use approval::{ActionPrompt, ActionReview, AppName, MAX_APPLICATIONS};
pub use attachments::ApprovedFile;
pub use pointer::PointerAction;
pub use profile::Profile;
use projection::Hub;
pub use projection::{Snapshot, Subscription};
pub use sync::{PluginSyncPlan, SyncFailure};
pub use transfers::{ImportHandle, InstallReview, Transfer, TransferAction, TransferState};
use workers::Workers;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    Lan,
    /// No LAN broadcasts or externally accessible sockets.
    Loopback,
}

#[derive(Clone, Debug)]
pub struct HostConfig {
    pub directory: PathBuf,
    pub network: Network,
    /// Session override, never written to the profile or editable from a window.
    pub display_name: Option<String>,
}

pub struct Host {
    appearance: Arc<Appearance>,
    journal: Journal,
    running: Mutex<Option<Running>>,
    reviewing: Mutex<()>,
    #[cfg(feature = "registry")]
    checking: Mutex<()>,
    #[cfg(feature = "registry")]
    scheduled: Mutex<synra_core::plugin_updates::MetadataBackoff>,
    hub: Arc<Mutex<Hub>>,
}

struct Running {
    state: Arc<State>,
    workers: Workers,
    commands: async_channel::Sender<plugins::Command>,
}

struct State {
    plugins_paused: bool,
    gestures: plugins::Gestures,
    plugin_commands: async_channel::WeakSender<plugins::Command>,
    compiler: Mutex<Option<synra_plugin_host::Backend>>,
    appearance: Arc<Appearance>,
    journal: Journal,
    #[cfg(any(test, feature = "test-peer"))]
    simulation: Option<simulation::Simulation>,
    name_overridden: bool,
    kernel: SharedHost,
    db: Arc<Mutex<SynraDb>>,
    events: Arc<synra_core::plugin_events::EventService>,
    outgoing: Arc<plugins::Outgoing>,
    outbound_workers: Mutex<Workers>,
    attachments: Mutex<attachments::Ledger>,
    imports: Mutex<transfers::Imports>,
    approval: approval::Desk,
    granted: async_channel::Sender<approval::Granted>,
    views: Arc<plugins::ViewSignals>,
    syncing: AtomicBool,
    directory: PathBuf,
    discovery: Arc<Mutex<DiscoveryService>>,
    scan: scan::Scan,
    revocations: revocations::Queue,
    stop: Cancellation,
    signals: signals::Signals,
    transfers: transfers::Desk,
    library: Mutex<Arc<plugins::PluginLibrary>>,
    notice: Mutex<Option<Event>>,
    // Kept as long as any worker can still use this profile.
    _lease: Arc<File>,
}

impl State {
    fn invalidate(&self) {
        self.signals.invalidate();
    }

    fn report(&self, event: Event) {
        self.journal.record(event);
        *self.notice.lock() = Some(event);
        // Pairing, discovery and unknown future events retain a full read.
        match event {
            Event::Scan
            | Event::ScanCancelled
            | Event::ClipboardWritten
            | Event::UrlDispatched
            | Event::ApplicationStarted
            | Event::ShortcutSent
            | Event::SelectionApproved
            | Event::SelectionUnavailable
            | Event::SelectionFailed(_)
            | Event::PluginFailed
            | Event::PluginChanged
            | Event::PluginInstalled
            | Event::PluginActivationFailed
            | Event::PluginReactivated
            | Event::PluginReply
            | Event::TransferStopped
            | Event::TransferExpired
            | Event::TransferFailed
            | Event::Received => self.signals.status(),
            _ => self.invalidate(),
        }
    }
}

impl Host {
    pub fn diagnostics(&self) -> Journal {
        self.journal.clone()
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.hub.lock().current.clone()
    }

    /// Subscribe and enqueue the initial snapshot under one publication lock.
    pub fn subscribe(&self) -> Subscription {
        self.hub.lock().subscribe()
    }

    pub fn shutdown(&self, timeout: Duration) -> Result<()> {
        let mut live = self.running.lock();
        let Some(runtime) = live.as_mut() else {
            return Ok(());
        };
        let started = Instant::now();
        runtime.stop();
        runtime
            .workers
            .join(timeout.saturating_sub(started.elapsed()))?;
        anyhow::ensure!(
            runtime
                .state
                .events
                .wait_stopped(timeout.saturating_sub(started.elapsed())),
            "等待插件事件停止超时"
        );
        runtime
            .state
            .outbound_workers
            .lock()
            .join(timeout.saturating_sub(started.elapsed()))?;
        let transfers = runtime.state.transfers.snapshot();
        self.hub.lock().close(transfers);
        self.journal.record(Event::Stopped);
        *live = None;
        Ok(())
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown(Duration::from_secs(8)) {
            eprintln!("synra: {error:#}");
        }
    }
}

impl Running {
    fn spawn(
        &mut self,
        name: &'static str,
        work: impl FnOnce(Arc<State>) + Send + 'static,
    ) -> Result<()> {
        let state = self.state.clone();
        self.workers.spawn(name, move || work(state))
    }

    fn stop(&self) {
        self.state.stop.cancel();
        self.state.revocations.close();
        self.state.stop_pointer();
        self.state.events.stop();
        self.state.outgoing.close();
        self.state.gestures.close();
        self.state.granted.close();
        self.commands.close();
        self.state.transfers.interrupt(None);
        self.state.signals.close();
        let desk = self.state.kernel.lock().pairing();
        desk.reset();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.state.stop.is_cancelled() {
            self.stop();
            let _ = self.workers.join(Duration::from_secs(8));
        }
    }
}

#[cfg(test)]
mod tests;
