//! Registry metadata selects a candidate. Only the verified bytes enter the review queue.
use anyhow::{Context, Result, ensure};
use std::sync::Arc;
use synra_core::install::{ReviewedPackage, unpack_published_tarball};
use synra_plugin_host::registry::Integrity;
use synra_registry::{RegistryKind, RegistrySource};
use synra_store::{PluginUpdateCheck, sqlite::now_ms};

use super::{
    Host, Listing, Manager, PluginKey, State, UpdateStatus, catalog::RegistryReview, check,
    packages,
};

mod ticket;
pub use ticket::DownloadTicket;

const MAX_ARCHIVE: u64 = 64 * 1024 * 1024;

enum Target {
    Upgrade(PluginKey, PluginUpdateCheck),
    New(Listing),
}

impl Target {
    fn id(&self) -> &synra_protocol::PluginId {
        match self {
            Self::Upgrade(key, _) => &key.id,
            Self::New(item) => &item.id,
        }
    }

    fn version(&self) -> Result<&str> {
        match self {
            Self::Upgrade(_, row) => row.available_version.as_deref().context("未找到更新"),
            Self::New(item) => Ok(&item.version),
        }
    }
}

pub(crate) struct Download {
    target: Target,
    ticket: DownloadTicket,
    source: RegistrySource,
    inline: Option<synra_plugin_api::Manifest>,
    package: ReviewedPackage,
}

impl Host {
    /// Fetch one previously checked candidate on a background executor.
    /// The user must still approve the published review before any installation.
    pub fn review_plugin_update(
        &self,
        key: PluginKey,
        status: &UpdateStatus,
        ticket: DownloadTicket,
    ) -> Result<()> {
        let _permit = self.checking.try_lock().context("正在读取插件来源")?;
        let (sources, expected) = {
            let state = self.update_state(&key)?;
            let sources = state.library.lock().sources.clone();
            let row = state
                .db
                .lock()
                .plugin_update_check(key.id.as_str())?
                .context("请重新检查更新")?;
            ensure!(
                status.order == row.request_order
                    && status.plugin_id == row.plugin_id
                    && status.available == row.available_version,
                "检查记录已变化"
            );
            (sources, row)
        };
        self.download(Target::Upgrade(key, expected), &sources, ticket)
    }

    pub fn review_listing(&self, item: &Listing, ticket: DownloadTicket) -> Result<()> {
        let _permit = self.checking.try_lock().context("正在读取插件来源")?;
        self.check_new(item)?;
        self.download(Target::New(item.clone()), &item.sources, ticket)
    }

    fn check_new(&self, item: &Listing) -> Result<()> {
        check::validate(self, &item.sources, None)?;
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        let library = state.library.lock();
        ensure!(
            library.review.is_none() && !library.installed.iter().any(|p| p.key.id == item.id),
            "请先处理现有安装，已安装插件请从设置检查更新"
        );
        Ok(())
    }

    fn download(
        &self,
        target: Target,
        sources: &super::UpdateSources,
        ticket: DownloadTicket,
    ) -> Result<()> {
        let (installed, selected) = match &target {
            Target::Upgrade(key, _) => (Some(key), None),
            Target::New(item) => (None, Some(&item.source)),
        };
        let version = target.version()?;
        let (source, mut document) =
            check::read(self, sources, target.id(), installed, selected, &|| {
                ticket.cancelled()
            })?;
        let latest = match &target {
            Target::Upgrade(_, row) => document.latest_upgrade(&row.current_version)?,
            Target::New(_) => Some(document.select(None)?),
        };
        ensure!(
            latest.is_some_and(|entry| entry.version == version),
            "最新版本已变化，请重新检查"
        );
        let entry = document
            .versions
            .remove(version)
            .context("未找到目标版本")?;
        if let Some(manifest) = &entry.synra {
            ensure!(
                &manifest.id == target.id() && manifest.version == version,
                "来源清单与目标版本不符"
            );
        }
        let integrity = entry.dist.integrity.as_deref().context("缺少插件包摘要")?;
        Integrity::parse("package", integrity).map_err(|_| anyhow::anyhow!("摘要格式无效"))?;
        let url = artifact_url(&source, target.id().as_str(), &entry.dist.tarball)?;
        // Release the document and profile before waiting for the artifact.
        drop(document);
        match &target {
            Target::New(item) => self.check_new(item)?,
            Target::Upgrade(key, expected) => {
                let state = self.update_state(key)?;
                ensure!(
                    state.db.lock().is_plugin_update_check_current(expected)?,
                    "检查结果已失效"
                );
            }
        }
        let response = check::fetch(self, &source, url, MAX_ARCHIVE, &|| ticket.cancelled())?;
        ensure!(!ticket.cancelled(), "下载已取消");
        ensure!(
            (200..300).contains(&response.status),
            "下载失败 HTTP {}",
            response.status
        );
        let scratch = tempfile::Builder::new().prefix("synra-update-").tempdir()?;
        let package = unpack_published_tarball(
            &response.body,
            Some(integrity),
            "package",
            scratch.path(),
            now_ms(),
        )
        .map_err(|e| anyhow::anyhow!("更新包校验失败 · {}", e.stage))?;
        drop(response);
        ensure!(!ticket.cancelled(), "下载已取消");
        self.prepare_review(move |_, db, backend| {
            let package = package
                .review(db, backend, &source, now_ms(), packages::facts())
                .map_err(packages::refusal)?;
            drop(scratch);
            Ok(super::review::Candidate::Registry(Box::new(Download {
                target,
                ticket,
                source,
                inline: entry.synra,
                package,
            })))
        })
    }

    fn update_state(&self, key: &PluginKey) -> Result<Arc<State>> {
        let state = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        ensure!(
            !state.stop.is_cancelled() && !state.plugins_paused,
            "当前不能升级插件"
        );
        let library = state.library.lock().clone();
        ensure!(library.review.is_none(), "请先处理已有安装请求");
        let plugin = library
            .installed
            .iter()
            .find(|p| p.key == *key)
            .context("插件状态已变化")?;
        ensure!(!plugin.enabled && !plugin.active, "请先停用插件再升级");
        let signer = plugin
            .signer
            .as_ref()
            .context("未签名的插件不能从注册表升级")?;
        ensure!(
            !library.fingerprint_revoked(&signer.fingerprint),
            "发布者密钥已吊销"
        );
        Ok(state)
    }
}

impl Manager {
    pub(super) fn review_download(&mut self, download: Download) -> Result<()> {
        let (guard, previous) = match &download.target {
            Target::Upgrade(key, expected) => {
                let (_, _, enabled) = self.current(key.clone())?;
                ensure!(
                    !enabled && self.db.is_plugin_update_check_current(expected)?,
                    "插件或来源已变化"
                );
                (
                    RegistryReview::Upgrade(expected.request_order),
                    Some(expected.current_version.as_str()),
                )
            }
            Target::New(item) => {
                ensure!(
                    super::UpdateSources::load(&self.db)? == item.sources
                        && self.db.plugin_authority(item.id.as_str())?.is_none(),
                    "来源或安装状态已变化"
                );
                (RegistryReview::New(item.sources.clone()), None)
            }
        };
        let package = download.package;
        let manifest = package.manifest();
        ensure!(
            &manifest.id == download.target.id()
                && manifest.version == download.target.version()?
                && package.previous_version() == previous,
            "安装包与所选插件不符"
        );
        ensure!(
            download
                .inline
                .as_ref()
                .is_none_or(|inline| inline == manifest),
            "安装包与来源声明的清单不一致"
        );
        let label = match download.source.kind() {
            RegistryKind::Static => format!("static:{}", download.source.url()),
            RegistryKind::Npm => download.source.url().to_owned(),
        };
        // Cancellation may win even while the verified candidate waits in the queue.
        if !download.ticket.publish() {
            return Ok(());
        }
        self.present(package, label, None, Some(guard))
    }
}

fn artifact_url(base: &RegistrySource, plugin: &str, link: &str) -> Result<String> {
    ensure!(
        !link.is_empty()
            && !link.contains('\\')
            && !link.starts_with("//")
            && !link.chars().any(|c| c.is_control() || c.is_whitespace()),
        "更新包地址无效"
    );
    if base.kind() == RegistryKind::Npm {
        let path = base.npm_artifact_path(link)?;
        return Ok(format!("{}{path}", base.url()));
    }
    let index = url::Url::parse(&format!("{}/{plugin}.json", base.url()))?;
    let url = index.join(link)?;
    ensure!(
        url.origin() == index.origin()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        "静态更新包必须与索引同源"
    );
    Ok(url.into())
}
