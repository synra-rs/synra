//! All network and archive work stays off the plugin worker and the GPUI thread.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use synra_core::{
    PeerLink, SendOptions, TransferSender, dial_peer,
    plugin::export_authorized,
    plugin_sync::{SyncRound, ask_plugin_status},
    reading_millis, send_prepared,
    transfer::DEFAULT_CHUNK_SIZE,
};
use synra_protocol::{TraceId, ids::SessionId, session::PluginQuery};
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

use super::{Arc, PluginSyncPlan, State, SyncFailure};

struct Prepared {
    state: Arc<State>,
    link: PeerLink,
    sender: TransferSender,
    // Keep the archive alive until the sender releases its handle.
    _scratch: tempfile::TempDir,
}

impl PluginSyncPlan {
    fn connect(&self, state: &State) -> Result<PeerLink> {
        self.validate(state)?;
        let (config, mut flags) = state.kernel.lock().dialling_parts();
        flags.timeout = Some(Duration::from_secs(2));
        let link = dial_peer(
            &config,
            flags,
            self.address,
            self.target,
            reading_millis(now_ms()),
        )
        .map_err(|_| anyhow::anyhow!("无法连接目标设备"))?
        .into_link();
        self.validate(state)?;
        Ok(link)
    }

    pub(super) fn ensure_missing(&self) -> Result<()> {
        let state = self.state.upgrade().context("宿主已停止")?;
        let mut link = self.connect(&state)?;
        let query = PluginQuery {
            plugin_id: self.key.id.clone(),
            capability: None,
        };
        let response = ask_plugin_status(
            &mut link,
            &query,
            now_ms(),
            Instant::now() + Duration::from_secs(5),
        )
        .context("无法确认对端安装状态")?;
        ensure!(
            response.installation.is_none(),
            "目标设备已安装该插件，请在对端管理"
        );
        self.validate(&state)
    }

    fn prepare(&self) -> Result<Prepared> {
        let state = self.state.upgrade().context("宿主已停止")?;
        self.validate(&state)?;
        let scratch = tempfile::Builder::new()
            .prefix(".sync-")
            .tempdir_in(&state.directory)?;
        let archive = scratch.path().join("plugin.synra");
        export_authorized(
            &SynraDb::open_read_only(&state.directory.join(DB_FILE_NAME))?,
            &state.directory.join("plugins"),
            &self.key.id,
            &self.version,
            &state.revocations()?,
            &archive,
        )
        .map_err(|why| anyhow::anyhow!("无法打包插件 · {why}"))?;
        let round = SyncRound {
            plugin_id: self.key.id.clone(),
            version: self.version.clone(),
            session: SessionId::new(),
        };
        let sender = TransferSender::open_bundle(&archive, DEFAULT_CHUNK_SIZE, &round)?;
        // Recheck after packaging. The peer may have installed it during confirmation.
        self.ensure_missing()?;
        let link = self.connect(&state)?;
        Ok(Prepared {
            state,
            link,
            sender,
            _scratch: scratch,
        })
    }

    /// Consumes a user-confirmed plan. Success means a verified file receipt only.
    pub fn confirm(self) -> Result<(), SyncFailure> {
        let mut prepared = self.prepare().map_err(|_| SyncFailure::NotSent)?;
        let state = &prepared.state;
        let total = prepared.sender.blocks().len();
        let mut acknowledged = total == 0;
        let mut options = SendOptions::new(TraceId::new(), now_ms(), self.expires);
        options.idle_timeout = Duration::from_secs(120);
        options.interactive_review = true;
        let last = Cell::new(Instant::now());
        send_prepared(
            &mut prepared.link,
            &mut prepared.sender,
            options,
            || {
                if state.stop.is_cancelled() {
                    return true;
                }
                if last.get().elapsed() < Duration::from_millis(100) {
                    return false;
                }
                last.set(Instant::now());
                self.validate(state).is_err()
            },
            |progress| acknowledged = progress.blocks as usize == total,
        )
        .map_err(|error| SyncFailure::during_send(&error, acknowledged))?;
        Ok(())
    }
}
