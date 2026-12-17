//! One profile, one kernel and one set of workers per application.
mod actions;
mod network;
mod projection;
mod workers;

use std::{
    fs::{self, File},
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, atomic::AtomicI64},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use synra_core::{
    DiscoveryService, Identity, LocalPeer, SharedHost, listener::Incoming, platform_of_os, shared,
    supervisor::Cancellation,
};
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

pub use actions::PairingAction;
use projection::Hub;
pub use projection::{Snapshot, Subscription};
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
    pub display_name: Option<String>,
}

pub struct Host {
    running: Mutex<Option<Running>>,
    hub: Arc<Mutex<Hub>>,
}

struct Running {
    state: Arc<State>,
    workers: Workers,
}

struct State {
    kernel: SharedHost,
    db: Mutex<SynraDb>,
    directory: PathBuf,
    discovery: Arc<Mutex<DiscoveryService>>,
    deadline: Arc<AtomicI64>,
    stop: Cancellation,
    dirty: async_channel::Sender<()>,
    notice: Mutex<Option<String>>,
    // Kept as long as any worker can still use this profile.
    _lease: File,
}

impl State {
    fn invalidate(&self) {
        let _ = self.dirty.try_send(());
    }

    fn report(&self, notice: impl Into<String>) {
        *self.notice.lock() = Some(notice.into());
        self.invalidate();
    }
}

impl Host {
    /// Start off the UI thread. The caller owns the returned host, workers only own its state.
    pub fn start(config: HostConfig) -> Result<Self> {
        let HostConfig {
            directory,
            network,
            display_name,
        } = config;
        fs::create_dir_all(&directory).context("无法创建独立资料目录")?;
        let db_path = directory.join(DB_FILE_NAME);
        let marker = directory.join("native-profile.lock");
        ensure!(
            !db_path.exists() || marker.is_file(),
            "请选择独立的原生资料目录"
        );
        let lease = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(marker)?;
        lease.try_lock().context("该资料目录已经在使用中")?;
        let mut db = SynraDb::open(&db_path)?;
        db.migrate()?;
        let os = std::env::consts::OS;
        let mut identity = Identity::load(&db, os, now_ms())?;
        let display_name = display_name.or_else(|| {
            (identity.display_name == synra_core::identity::DEFAULT_DISPLAY_NAME).then(|| {
                format!(
                    "Synra · {}",
                    identity
                        .device_id
                        .to_string()
                        .chars()
                        .take(6)
                        .collect::<String>()
                )
            })
        });
        if let Some(name) = display_name {
            identity.rename(&db, &name, now_ms())?;
        }
        let local = LocalPeer::new(
            identity.device_id,
            identity.display_name.clone(),
            platform_of_os(os),
            env!("CARGO_PKG_VERSION"),
        );
        let mut kernel = synra_core::Host::new(identity, local);
        let ip = match network {
            Network::Lan => Ipv4Addr::UNSPECIFIED,
            Network::Loopback => Ipv4Addr::LOCALHOST,
        };
        let tcp = kernel.listen_on((ip, 0).into())?;
        let stop = Cancellation::new();
        let incoming = Incoming::new(&kernel, &stop)?;
        let announcement = kernel.local_peer().announcement(tcp.port());
        let discovery = match network {
            Network::Lan => DiscoveryService::bind(announcement),
            Network::Loopback => DiscoveryService::bind_loopback(announcement),
        }
        .context("无法启动设备发现")?;

        let (dirty, changes) = async_channel::bounded(1);
        let wake = dirty.clone();
        kernel.pairing().set_sink(Arc::new(move || {
            let _ = wake.try_send(());
        }));
        let state = Arc::new(State {
            kernel: shared(kernel),
            db: Mutex::new(db),
            directory,
            discovery: Arc::new(Mutex::new(discovery)),
            deadline: Arc::new(AtomicI64::new(0)),
            stop,
            dirty,
            notice: Mutex::new(None),
            _lease: lease,
        });

        let hub = Arc::new(Mutex::new(Hub::new(&state)?));
        let mut running = Running {
            state,
            workers: Workers::default(),
        };
        let publisher = Arc::clone(&hub);
        running.spawn("projection", move |state| {
            projection::run(&state, &changes, &publisher)
        })?;
        running.spawn("listener", move |state| network::listen(&state, incoming))?;
        running.spawn("discovery", network::discover)?;
        Ok(Self {
            running: Mutex::new(Some(running)),
            hub,
        })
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
        runtime.stop();
        self.hub.lock().close();
        runtime.workers.join(timeout)?;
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
        self.state.dirty.close();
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
