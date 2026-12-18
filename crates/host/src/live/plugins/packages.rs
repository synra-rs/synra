//! Review, commit and remove packages while the runtime is stopped for this plugin.
use super::{Manager, PackageReview, State, catalog::requested};
use crate::live::{TransferState, transfers::IncomingBundle};
use anyhow::{Context, Result, bail, ensure};
use std::{fs, path::PathBuf, sync::Arc};
use synra_core::install;
use synra_plugin_host::verify::HostFacts;
use synra_protocol::{PluginId, RequestId};
use synra_store::sqlite::now_ms;

pub(super) fn facts() -> HostFacts {
    HostFacts {
        wit: synra_plugin_host::host_world(),
        platform: super::HOST_KIND.into(),
        has_network: false,
        actions: Vec::new(),
    }
}

pub(super) fn refusal(reason: install::InstallRefusal) -> anyhow::Error {
    if reason.stage == "integrity" {
        return anyhow::anyhow!("插件包校验失败");
    }
    if reason.stage == "runtime" {
        return anyhow::anyhow!("仅支持纯 Wasm 组件，请移除旧版 Web 界面后重新打包");
    }
    anyhow::anyhow!(
        "插件包校验或写入失败 · {} · {}",
        reason.stage,
        reason.reason
    )
}

impl IncomingBundle {
    fn validate(&self, db: &synra_store::SynraDb) -> Result<()> {
        ensure!(
            db.paired_device(&self.peer.to_string())?
                .is_some_and(|row| !row.blocked && row.paired_at_ms == self.paired_at),
            "发送设备的配对已变化"
        );
        ensure!(
            db.active_plugin(self.id.as_str())?.is_none(),
            "本机已安装该插件"
        );
        Ok(())
    }
}

impl Manager {
    pub(super) fn review_received(&mut self, state: &Arc<State>, id: RequestId) -> Result<()> {
        ensure!(self.pending.is_none(), "请先处理已有安装请求");
        let transfers = state.transfers.snapshot();
        let transfer = transfers
            .iter()
            .find(|entry| entry.id == id && entry.status == TransferState::Received)
            .context("未找到已接收的插件包")?;
        let incoming = transfer.bundle.clone().context("该文件不是同步的插件包")?;
        incoming.validate(&self.db)?;
        let path = transfer.saved_path.as_deref().context("未找到插件包")?;
        self.review(state, path.to_owned(), Some((incoming, transfer.total)))
    }

    pub(super) fn review(
        &mut self,
        state: &Arc<State>,
        path: PathBuf,
        received: Option<(IncomingBundle, u64)>,
    ) -> Result<()> {
        ensure!(self.pending.is_none(), "请先处理已有安装请求");
        ensure!(
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("synra")),
            "请选择 .synra 插件包"
        );
        let backend = self.engine(state)?;
        let scratch = tempfile::Builder::new()
            .prefix(".review-")
            .tempdir_in(&state.directory)?;
        let source = match &received {
            Some((offer, size)) => install::PackageSource::Received {
                path: &path,
                size: *size,
                digest: &offer.digest,
            },
            None => install::PackageSource::Local(&path),
        };
        let package = source
            .review(&self.db, &backend, scratch.path(), now_ms(), facts())
            .map_err(refusal)?;
        self.present(
            package,
            path.display().to_string(),
            received.map(|(offer, _)| offer),
            None,
        )
    }

    pub(super) fn present(
        &mut self,
        package: install::ReviewedPackage,
        source: String,
        incoming: Option<IncomingBundle>,
        registry: Option<super::catalog::RegistryReview>,
    ) -> Result<()> {
        let manifest = package.manifest();
        if let Some(offer) = &incoming {
            ensure!(
                manifest.id == offer.id
                    && manifest.version == offer.version
                    && package.previous_version().is_none(),
                "插件包与接收时声明的身份或版本不符"
            );
        }
        ensure!(
            !self
                .db
                .plugin_authority(manifest.id.as_str())?
                .is_some_and(|a| a.enabled),
            "请先停用已安装的版本再升级"
        );
        let card = PackageReview {
            request: RequestId::new(),
            incoming,
            source,
            registry,
            id: manifest.id.clone(),
            title: manifest.title.clone(),
            version: manifest.version.clone(),
            previous: package.previous_version().map(str::to_owned),
            publisher: manifest.publisher.id.clone(),
            fingerprint: package.fingerprint().map(str::to_owned),
            capabilities: requested(manifest),
            warnings: package.warnings().to_vec(),
        };
        self.pending = Some((card, package));
        Ok(())
    }

    pub(super) fn resolve(&mut self, token: RequestId, install: bool) -> Result<()> {
        let (card, package) = self
            .pending
            .take_if(|(card, _)| card.request == token)
            .context("安装请求已失效")?;
        if install {
            if let Some(offer) = &card.incoming {
                offer.validate(&self.db)?;
            }
            match card.registry {
                None => (),
                #[cfg(feature = "registry")]
                Some(super::catalog::RegistryReview::Stale) => bail!("来源已变化，请重新下载"),
                #[cfg(feature = "registry")]
                Some(super::catalog::RegistryReview::New(sources)) => {
                    ensure!(
                        super::UpdateSources::load(&self.db)? == sources
                            && self.db.plugin_authority(card.id.as_str())?.is_none(),
                        "来源或安装状态已变化"
                    );
                }
                Some(super::catalog::RegistryReview::Upgrade(order)) => {
                    ensure!(
                        self.db
                            .plugin_update_check(card.id.as_str())?
                            .is_some_and(|row| row.request_order == order
                                && row.available_version.as_deref() == Some(&card.version)),
                        "来源或检查结果已变化，请重新检查"
                    );
                }
            }
            if card.previous.is_none() {
                // A crash after uninstall must not give a fresh install a home shortcut.
                super::favorites::Favorites::load(&self.db)?.set(
                    &self.db,
                    card.id.as_str(),
                    false,
                )?;
            }
            package
                .install(&mut self.db, &self.root, now_ms())
                .map_err(refusal)?;
            self.failures.remove(&card.id);
        }
        Ok(())
    }

    pub(super) fn remove(&mut self, id: &PluginId) -> Result<()> {
        let directory = self.root.join(synra_store::sanitise_component(id.as_str()));
        let trash = self
            .root
            .with_file_name(format!(".remove-{}", RequestId::new()));
        let moved = directory.try_exists()?;
        if moved {
            fs::rename(&directory, &trash)?;
        }
        let removed = self.db.remove_plugin(id.as_str());
        if !matches!(removed, Ok(true)) {
            if moved {
                fs::rename(&trash, directory)?;
            }
            removed?;
            bail!("插件已卸载");
        }
        self.retire(id, false);
        let cleanup = super::favorites::Favorites::load(&self.db)
            .and_then(|list| list.set(&self.db, id.as_str(), false));
        if moved {
            synra_store::remove_tree(self.root.parent().context("资料目录不可用")?, &trash)
                .context("已卸载，旧文件清理失败")?;
        }
        cleanup.context("已卸载，收藏记录清理失败")
    }
}
