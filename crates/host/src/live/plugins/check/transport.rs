//! Guard every registry hop against changes in the active host, sources and plugin.
use anyhow::{Context, Result, bail, ensure};
use synra_core::network::{IpPolicy, NetworkGuard};
use synra_registry::{Packument, RegistryKind, RegistrySource};

use super::{Host, PluginKey, UpdateSources};

pub(in crate::live::plugins) fn validate(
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
            && installed.is_none_or(|key| library
                .find_by_id(key.id.as_str())
                .is_some_and(|p| p.key == *key)),
        "来源或插件已变化"
    );
    drop(library);
    ensure!(
        UpdateSources::load(&state.db.lock())? == *sources,
        "来源已变化"
    );
    Ok(())
}

pub(in crate::live::plugins) fn read(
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

pub(in crate::live::plugins) fn fetch(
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
