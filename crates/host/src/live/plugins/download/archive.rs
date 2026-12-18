//! Same-origin and integrity checks apply equally to user and scheduled downloads.
use anyhow::{Context, Result, ensure};
use synra_core::install::{ReviewedPackage, UnpackedTarball, unpack_published_tarball};
use synra_plugin_host::{Backend, registry::Integrity};
use synra_registry::{RegistryKind, RegistrySource, Version};
use synra_store::{SynraDb, sqlite::now_ms};

use super::{Host, check, packages};

const MAX_ARCHIVE: u64 = 64 * 1024 * 1024;

pub(in crate::live::plugins) struct Archive {
    package: UnpackedTarball,
    _scratch: tempfile::TempDir,
}

impl Archive {
    pub(in crate::live::plugins) fn fetch(
        host: &Host,
        source: &RegistrySource,
        entry: &Version,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        let integrity = entry.dist.integrity.as_deref().context("缺少插件包摘要")?;
        Integrity::parse("package", integrity).map_err(|_| anyhow::anyhow!("摘要格式无效"))?;
        let url = artifact_url(source, &entry.name, &entry.dist.tarball)?;
        let response = check::fetch(host, source, url, MAX_ARCHIVE, cancelled)?;
        ensure!(!cancelled(), "下载已取消");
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
        ensure!(!cancelled(), "下载已取消");
        Ok(Self {
            package,
            _scratch: scratch,
        })
    }

    pub(in crate::live::plugins) fn review(
        self,
        db: &SynraDb,
        backend: &Backend,
        source: &RegistrySource,
        entry: &Version,
    ) -> Result<ReviewedPackage> {
        let package = self
            .package
            .review(db, backend, source, now_ms(), packages::facts())
            .map_err(packages::refusal)?;
        let manifest = package.manifest();
        ensure!(
            manifest.id.as_str() == entry.name && manifest.version == entry.version,
            "安装包与所选插件不符"
        );
        ensure!(
            entry.synra.as_ref().is_none_or(|inline| inline == manifest),
            "安装包与来源声明的清单不一致"
        );
        Ok(package)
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
