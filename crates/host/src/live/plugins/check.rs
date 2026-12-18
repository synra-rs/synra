//! Manual and scheduled checks share one metadata request. The plugin worker never waits on HTTP.
use anyhow::{Context, Result, bail, ensure};
use synra_core::network::{IpPolicy, NetworkGuard};
use synra_registry::{Packument, RegistryKind, RegistrySource};
use synra_store::{PluginUpdateCheck, sqlite::now_ms};

use super::{Command, Host, Manager, PluginKey, UpdateSources};

pub(super) struct Offer {
    pub check: PluginUpdateCheck,
    pub source: RegistrySource,
    pub entry: synra_registry::Version,
}

impl Host {
    /// Run on the caller's background executor, outside the host and plugin locks.
    pub fn check_plugin_update(&self, key: PluginKey, sources: &UpdateSources) -> Result<()> {
        let _permit = self.checking.try_lock().context("正在检查更新")?;
        self.check_registry(key, sources, None).map(drop)
    }

    pub(super) fn check_registry(
        &self,
        key: PluginKey,
        sources: &UpdateSources,
        baseline: Option<u64>,
    ) -> Result<Option<Offer>> {
        let state = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        ensure!(!state.plugins_paused, "安全模式下无法检查更新");
        let library = state.library.lock().clone();
        ensure!(
            baseline.is_none_or(|rev| rev == library.revision),
            "检查已过期"
        );
        let plugin = library
            .installed
            .iter()
            .find(|p| p.key == key)
            .context("插件已变化")?;
        let order = state.db.lock().begin_plugin_update_check()?;
        // A stalled socket must not keep the profile lease alive after shutdown.
        let cancelled = self.check_cancellation(&state, baseline);
        drop(state);
        let (source, mut document) = read(self, sources, &key.id, Some(&key), None, &cancelled)?;
        ensure!(!cancelled(), "后台检查已让位");
        let latest = document.latest_upgrade(&plugin.version)?;
        let mut added = Vec::new();
        if let Some(entry) = latest
            && let Some(manifest) = &entry.synra
        {
            ensure!(
                manifest.id == key.id && manifest.version == entry.version,
                "清单与更新版本不符"
            );
            added = manifest
                .capabilities
                .iter()
                .filter(|cap| !plugin.capabilities.iter().any(|old| old.name == cap.cap))
                .map(|cap| cap.cap.clone())
                .collect();
        }
        let check = PluginUpdateCheck {
            plugin_id: key.id.to_string(),
            current_version: plugin.version.clone(),
            registry: sources.raw(),
            checked_at_ms: now_ms(),
            request_order: order,
            available_version: latest.map(|entry| entry.version.clone()),
            added_capabilities: added,
            attempts: 0,
            retry_at_ms: None,
        };
        let (reply, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Checked(
            key,
            Box::new(check.clone()),
            baseline,
            reply,
        ))?;
        wait.recv_blocking().context("插件服务已停止")??;
        let Some(version) = &check.available_version else {
            return Ok(None);
        };
        let entry = document
            .versions
            .remove(version)
            .context("来源未提供目标版本")?;
        Ok(Some(Offer {
            check,
            source,
            entry,
        }))
    }
}

impl Manager {
    pub(super) fn record_check(
        &self,
        state: &super::State,
        key: PluginKey,
        check: PluginUpdateCheck,
        baseline: Option<u64>,
    ) -> Result<()> {
        if let Some(revision) = baseline {
            ensure!(
                self.pending.is_none()
                    && state.library.lock().revision == revision
                    && synra_core::plugin_updates::configured_policy(&self.db).is_some(),
                "后台检查已过期"
            );
        }
        self.current(key)?;
        ensure!(
            self.db.save_plugin_update_check(&check)?,
            "来源、插件或检查结果已变化"
        );
        if baseline.is_some() {
            // No management command ran since the baseline. Only this ordered
            // check changed. Avoid reopening every manifest for each plugin.
            let mut library = state.library.lock().clone();
            let next = std::sync::Arc::make_mut(&mut library);
            let status = super::UpdateStatus::from(check);
            match next
                .checks
                .binary_search_by(|item| item.plugin_id.cmp(&status.plugin_id))
            {
                Ok(index) => next.checks[index] = status,
                Err(index) => next.checks.insert(index, status),
            }
            next.revision += 1;
            *state.library.lock() = library;
            let _ = state.dirty.try_send(());
        } else {
            super::publish(state, self.catalog());
        }
        Ok(())
    }
}

pub(super) fn validate(
    host: &Host,
    sources: &UpdateSources,
    installed: Option<&PluginKey>,
) -> Result<()> {
    let state = host
        .running
        .lock()
        .as_ref()
        .context("宿主已停止")?
        .state
        .clone();
    ensure!(
        !state.stop.is_cancelled() && !state.plugins_paused,
        "插件服务不可用"
    );
    let library = state.library.lock();
    ensure!(
        library.sources == *sources
            && installed.is_none_or(|key| library.installed.iter().any(|p| p.key == *key)),
        "来源或插件已变化"
    );
    drop(library);
    ensure!(
        UpdateSources::load(&state.db.lock())? == *sources,
        "来源已变化"
    );
    Ok(())
}

pub(super) fn read(
    host: &Host,
    sources: &UpdateSources,
    id: &synra_protocol::PluginId,
    installed: Option<&PluginKey>,
    selected: Option<&RegistrySource>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(RegistrySource, Packument)> {
    let config = sources.parse()?;
    ensure!(!config.sources().is_empty(), "请先配置插件来源");
    let package = id.as_str();
    for base in config
        .sources()
        .iter()
        .filter(|base| selected.is_none_or(|s| s == *base))
    {
        ensure!(!cancelled(), "下载已取消");
        validate(host, sources, installed)?;
        let path = match base.kind() {
            RegistryKind::Static => format!("{package}.json"),
            RegistryKind::Npm => package.replace('/', "%2F"),
        };
        let url = format!("{}/{path}", base.url());
        let Ok(response) = fetch(host, base, url, 8 * 1024 * 1024, cancelled) else {
            continue;
        };
        match response.status {
            200..=299 => (),
            404 | 408 | 429 | 500..=599 => continue,
            status => bail!("HTTP {status}"),
        }
        let Ok(text) = std::str::from_utf8(&response.body) else {
            continue;
        };
        let document = match base.kind() {
            RegistryKind::Static => synra_registry::parse_static_index(text)
                .ok()
                .map(|index| index.document),
            RegistryKind::Npm => Packument::parse(text).ok(),
        };
        let Some(document) = document else { continue };
        ensure!(
            document.name == package
                && document
                    .versions
                    .values()
                    .all(|entry| entry.name == package),
            "来源返回了其他插件"
        );
        return Ok((base.clone(), document));
    }
    bail!("未找到插件或来源不可用")
}

pub(super) fn fetch(
    host: &Host,
    base: &RegistrySource,
    url: String,
    max_response_bytes: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<synra_fetch::BinaryResponse> {
    let stop = host
        .running
        .lock()
        .as_ref()
        .context("宿主已停止")?
        .state
        .stop
        .clone();
    let guard = NetworkGuard::for_hosts(&[base.host().to_owned()])
        .allowing_insecure(base.loopback())
        .with_policy(IpPolicy {
            allow_loopback: base.loopback(),
            ..IpPolicy::default()
        });
    let client = synra_fetch::Client::new(
        guard,
        synra_fetch::Limits {
            max_response_bytes,
            max_redirects: 0,
            ..Default::default()
        },
    );
    client
        .fetch_bytes_cancellable(
            &synra_fetch::Request {
                method: "GET".into(),
                url,
                headers: Default::default(),
                body: None,
            },
            &|| stop.is_cancelled() || cancelled(),
        )
        .map_err(|_| anyhow::anyhow!("来源不可用"))
}
