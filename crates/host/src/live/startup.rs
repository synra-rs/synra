//! Open the profile and bring up all workers as a single operation.
use std::net::Ipv4Addr;

use anyhow::Context;
use synra_core::{Identity, LocalPeer, listener::Incoming, platform_of_os, shared};
use synra_store::{DB_FILE_NAME, sqlite::now_ms};

use super::*;

#[cfg(test)]
mod tests;

impl Host {
    /// Start off the UI thread. The caller owns the returned host, workers only own its state.
    pub fn start(config: HostConfig) -> Result<Self> {
        Profile::claim(config)?
            .context("该资料目录已经在使用中")?
            .start()
    }

    pub(super) fn open(
        config: HostConfig,
        lease: Arc<File>,
        startup: StartupPreferences,
        recovery: Recovery,
    ) -> Result<Self> {
        let HostConfig {
            directory,
            network,
            display_name,
        } = config;
        let db_path = directory.join(DB_FILE_NAME);
        let mut db = SynraDb::open(&db_path)?;
        db.migrate()?;
        transfers::recover_files(&db, &directory)?;
        let rows = db.config()?;
        let appearance = Arc::new(Appearance::load(&rows, startup));
        let os = std::env::consts::OS;
        let first_start = db.identity()?.is_none();
        let mut identity = Identity::load(&db, os, now_ms())?;
        if first_start {
            // The UUIDv7 prefix is a timestamp shared by devices set up together.
            let suffix = identity.device_id.as_uuid().as_u128() as u32;
            identity.rename(&db, &format!("Synra · {suffix:08x}"), now_ms())?;
        }
        let name_overridden = display_name.is_some();
        if let Some(name) = display_name {
            identity.display_name = Self::check_name(&name, appearance.language())?;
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

        let (signals, changes) = signals::Signals::channel();
        let pairing = signals.clone();
        kernel
            .pairing()
            .set_sink(Arc::new(move || pairing.invalidate()));
        let db = Arc::new(Mutex::new(db));
        let events = synra_core::plugin_events::EventService::new(db.clone());
        let (granted, actions) = async_channel::bounded(8);
        let journal = Journal::new();
        journal.record(Event::Started);
        if let Some(event) = recovery.event() {
            journal.record(event);
        }
        let (commands, requests) = async_channel::bounded(8);
        let (gestures, samples) = plugins::Gestures::new();
        let (revocations, wake) = super::revocations::Queue::load(&db.lock())?;
        let state = Arc::new(State {
            revocations,
            gestures,
            plugin_commands: commands.downgrade(),
            plugins_paused: recovery.plugins_paused(),
            appearance: appearance.clone(),
            journal: journal.clone(),
            #[cfg(any(test, feature = "test-peer"))]
            simulation: (network == Network::Loopback).then(simulation::Simulation::default),
            name_overridden,
            kernel: shared(kernel),
            db,
            events,
            outgoing: Arc::default(),
            outbound_workers: Mutex::default(),
            attachments: Mutex::default(),
            imports: Mutex::default(),
            approval: approval::Desk::new(network, &rows),
            granted,
            compiler: Mutex::default(),
            views: Arc::default(),
            syncing: AtomicBool::new(false),
            directory,
            discovery: Arc::new(Mutex::new(discovery)),
            scan: scan::Scan::default(),
            stop,
            transfers: transfers::Desk::new(signals.progress()),
            library: Mutex::default(),
            signals,
            notice: Mutex::new(None),
            _lease: lease,
        });

        if network == Network::Lan && synra_platform::pointer::supported() {
            state.register_pointer(Arc::new(synra_platform::pointer::native))?;
        }
        let hub = Arc::new(Mutex::new(Hub::new(&state)));
        let mut running = Running {
            state,
            workers: Workers::default(),
            commands,
        };
        if cfg!(any(windows, test, feature = "test-peer")) {
            running.spawn("system-actions", move |state| {
                approval::run(&state, actions)
            })?;
        }
        let publisher = Arc::clone(&hub);
        running.spawn("projection", move |state| {
            projection::run(&state, &changes, &publisher)
        })?;
        running.spawn("listener", move |state| network::listen(&state, incoming))?;
        running.spawn("revocations", move |state| state.deliver_pending(&wake))?;
        running.spawn("discovery", network::discover)?;
        running.spawn("gestures", move |state| state.gestures.run(&samples))?;
        running.spawn("plugins", move |state| plugins::run(&state, &requests))?;
        #[cfg(test)]
        tests::before_last_worker(tcp, &running)?;
        for name in outbox::WORKERS {
            let outgoing = running.state.outgoing.clone();
            let kernel = running.state.kernel.clone();
            running
                .workers
                .spawn(name, move || plugins::send_events(&outgoing, &kernel))?;
        }
        Ok(Self {
            running: Mutex::new(Some(running)),
            #[cfg(feature = "registry")]
            checking: Mutex::new(()),
            #[cfg(feature = "registry")]
            scheduled: Mutex::default(),
            reviewing: Mutex::new(()),
            hub,
            appearance,
            journal,
        })
    }
}
