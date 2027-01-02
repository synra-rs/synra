use std::{fs, sync::Arc};

use anyhow::{Context, Result, ensure};
use synra_core::{dispatch::PluginSet, plugin, reading_millis};
use synra_plugin_api::revocation::RevocationList;
use synra_plugin_host::{Backend, BackendKind, engine, quota::Quota};
use synra_protocol::PluginId;
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

use super::{Manager, State, access::NativeAccess};

impl State {
    pub(super) fn compiler(&self) -> Result<Backend> {
        let mut slot = self.compiler.lock();
        if let Some(backend) = &*slot {
            return Ok(backend.clone());
        }
        let engine = engine::WasmtimeBackend::new(BackendKind::WasmtimeCranelift)?;
        let backend = Backend::new(Arc::new(engine));
        engine::check_enforceable(&backend, &Quota::default())?;
        *slot = Some(backend.clone());
        Ok(backend)
    }

    pub(in crate::live) fn revocations(&self) -> Result<RevocationList> {
        match fs::read_to_string(self.directory.join("revocations.json")) {
            Ok(text) => Ok(RevocationList::parse(&text)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(RevocationList::empty())
            }
            Err(error) => Err(error.into()),
        }
    }
}

impl Manager {
    pub(super) fn open(state: &Arc<State>) -> Result<Self> {
        let db = SynraDb::open(&state.directory.join(DB_FILE_NAME))?;
        let mut manager = Self {
            audit: super::audit::Trail::new(&db, state.journal.clone()),
            views: state.views.clone(),
            pages: Default::default(),
            next_page: 0,
            db,
            root: state.directory.join("plugins"),
            runtime: None,
            pending: None,
            failures: Default::default(),
            manifests: Default::default(),
        };
        // Repair the filesystem before any guest loads. This does not change
        // trust, enablement or the safe-mode decision for this boot.
        match synra_core::install::recover_installations(&manager.db, &manager.root) {
            Ok(issues) => manager.failures.extend(issues),
            Err(_) => state.journal.record(super::super::Event::PluginFailed),
        }
        if state.plugins_paused {
            return Ok(manager);
        }
        for row in manager.db.plugins()?.into_iter().filter(|r| r.should_run()) {
            if state.stop.is_cancelled() {
                break;
            }
            let id = PluginId::try_from(row.plugin_id)?;
            if manager.failures.contains_key(&id) {
                continue;
            }
            if let Err(error) = manager.activate(state, &id) {
                manager.failures.insert(id, error.to_string());
            }
        }
        Ok(manager)
    }

    /// Profiles without plugins never construct the compiler or its epoch worker.
    pub(super) fn engine(&mut self, state: &Arc<State>) -> Result<Backend> {
        ensure!(!state.plugins_paused, "安全模式下无法运行插件");
        if let Some(set) = self.runtime.as_ref() {
            return Ok(set.lock().backend().clone());
        }
        let backend = state.compiler()?;
        let access = Arc::new(NativeAccess(Arc::downgrade(state)));
        let views = state.views.clone();
        self.runtime = Some(
            PluginSet::new(backend.clone(), access)
                .with_audit_sink(self.audit.sink())
                .with_change_sink(Arc::new(move |id, change| views.guest(id, change)))
                .with_event_delivery(state.events.clone())
                .into_shared()
                .map_err(|error| anyhow::anyhow!("{error}"))?,
        );
        if let Some(runtime) = self.runtime.as_ref() {
            state.gestures.bind(runtime);
        }
        Ok(backend)
    }

    pub(super) fn activate(&mut self, state: &Arc<State>, id: &PluginId) -> Result<()> {
        self.engine(state)?;
        // File I/O and digest checks must not stall dispatch to unrelated guests.
        let prepared =
            plugin::PreparedActivation::prepare(&self.db, &self.root, id, &state.revocations()?)
                .map_err(anyhow::Error::msg)?;
        let revocations = state.revocations()?;
        let mut set = self.runtime.as_ref().context("无法创建插件引擎")?.lock();
        ensure!(!set.contains(id), "插件已在运行");
        let config = plugin::activation_config(set.host().as_ref());
        prepared
            .activate(&mut set, &self.db, &revocations, &config)
            .map_err(anyhow::Error::msg)
    }

    pub(super) fn reload(&mut self, state: &Arc<State>, id: &PluginId) -> Result<()> {
        {
            // Exclude remote dispatch across the revision change. A failed
            // write leaves the old session intact. Once committed, never call
            // the old guest again, even if the current bytes fail validation.
            let runtime = self.runtime.clone();
            let mut set = runtime.as_ref().map(|shared| shared.lock());
            ensure!(
                self.db.invalidate_plugin_authority(id.as_str())?,
                "插件已卸载"
            );
            self.invalidate_page(id);
            if let Some(set) = set.as_mut() {
                set.unload(id);
            }
        }
        state.stop_pointer_if(|request| request.plugin_id == *id);
        self.failures.remove(id);
        self.activate(state, id).inspect_err(|error| {
            self.failures.insert(id.clone(), error.to_string());
        })
    }

    pub(super) fn retire(&mut self, id: &PluginId, graceful: bool) {
        self.invalidate_page(id);
        if let Some(shared) = &self.runtime {
            let mut set = shared.lock();
            if graceful && set.contains(id) {
                plugin::deactivate(&mut set, id, reading_millis(now_ms()));
            } else {
                set.unload(id);
            }
        }
        self.failures.remove(id);
    }

    pub(super) fn shutdown(&mut self) {
        self.invalidate_all_pages();
        if let Some(shared) = &self.runtime {
            let mut set = shared.lock();
            for id in set.ids() {
                plugin::deactivate(&mut set, &id, reading_millis(now_ms()));
            }
        }
    }
}
