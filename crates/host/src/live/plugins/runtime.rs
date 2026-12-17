use std::{fs, sync::Arc};

use anyhow::{Context, Result, ensure};
use synra_core::{dispatch::PluginSet, plugin, reading_millis};
use synra_plugin_api::revocation::RevocationList;
use synra_plugin_host::{Backend, BackendKind, engine, quota::Quota};
use synra_protocol::PluginId;
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

use super::{Manager, State, access::NativeAccess};

impl Manager {
    pub(super) fn open(state: &Arc<State>) -> Result<Self> {
        let mut manager = Self {
            db: SynraDb::open(&state.directory.join(DB_FILE_NAME))?,
            root: state.directory.join("plugins"),
            runtime: None,
            pending: None,
            failures: Default::default(),
        };
        for row in manager.db.plugins()?.into_iter().filter(|r| r.should_run()) {
            if state.stop.is_cancelled() {
                break;
            }
            let id = PluginId::try_from(row.plugin_id)?;
            if let Err(error) = manager.activate(state, &id) {
                manager.failures.insert(id, error.to_string());
            }
        }
        Ok(manager)
    }

    /// Profiles without plugins never construct the compiler or its epoch worker.
    pub(super) fn engine(&mut self, state: &Arc<State>) -> Result<Backend> {
        if let Some(set) = self.runtime.as_ref() {
            return Ok(set.backend().clone());
        }
        let engine = engine::WasmtimeBackend::new(BackendKind::WasmtimeCranelift)?;
        let backend = Backend::new(Arc::new(engine));
        engine::check_enforceable(&backend, &Quota::default())?;
        let access = Arc::new(NativeAccess(Arc::downgrade(state)));
        self.runtime = Some(PluginSet::new(backend.clone(), access));
        Ok(backend)
    }

    pub(super) fn activate(&mut self, state: &Arc<State>, id: &PluginId) -> Result<()> {
        let revocations = match fs::read_to_string(state.directory.join("revocations.json")) {
            Ok(text) => RevocationList::parse(&text)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => RevocationList::empty(),
            Err(error) => return Err(error.into()),
        };
        self.engine(state)?;
        let set = self.runtime.as_mut().context("无法创建插件引擎")?;
        ensure!(!set.contains(id), "插件已在运行");
        let config = plugin::activation_config(set.host().as_ref());
        plugin::load_authorized(set, &self.db, &self.root, id, &revocations, &config)
            .map_err(anyhow::Error::msg)
    }

    pub(super) fn retire(&mut self, id: &PluginId, graceful: bool) {
        if let Some(set) = self.runtime.as_mut() {
            if graceful && set.contains(id) {
                plugin::deactivate(set, id, reading_millis(now_ms()));
            } else {
                set.unload(id);
            }
        }
        self.failures.remove(id);
    }

    pub(super) fn shutdown(&mut self) {
        if let Some(set) = self.runtime.as_mut() {
            for id in set.ids() {
                plugin::deactivate(set, &id, reading_millis(now_ms()));
            }
        }
    }
}
