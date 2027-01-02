//! Review, commit and remove packages while the runtime is stopped for this plugin.
use super::{Manager, PackageReview, capabilities::requested};
use crate::live::transfers::IncomingBundle;
use anyhow::{Context, Result, ensure};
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
    pub(super) fn validate(&self, db: &synra_store::SynraDb) -> Result<()> {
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
    pub(super) fn present(
        &mut self,
        package: install::ReviewedPackage,
        source: String,
        incoming: Option<IncomingBundle>,
        registry: Option<super::catalog::RegistryReview>,
        renderer: super::renderer::Renderer,
    ) -> Result<()> {
        package.revalidate(&self.db).map_err(refusal)?;
        let manifest = package.manifest();
        if let Some(offer) = &incoming {
            ensure!(
                manifest.id == offer.id
                    && manifest.version == offer.version
                    && package.previous_version().is_none(),
                "插件包与接收时声明的身份或版本不符"
            );
        }
        let card = PackageReview {
            valid: true,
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
            missing_view_component: renderer.missing(manifest.runtime.view.as_ref()),
        };
        self.pending = Some((card, package));
        Ok(())
    }

    pub(super) fn resolve(
        &mut self,
        state: &super::State,
        token: RequestId,
        install: bool,
    ) -> Result<()> {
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
                Some(super::catalog::RegistryReview::Stale) => {
                    anyhow::bail!("来源已变化，请重新下载")
                }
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
                super::favorites::Favorites::load(&self.db)?.forget(&self.db, card.id.as_str())?;
            }
            // Serialize the filesystem/DB switch with remote dispatch. A refused
            // write leaves the running instance and its foreground page intact.
            let runtime = self.runtime.clone().filter(|_| card.previous.is_some());
            let mut set = runtime.as_ref().map(|runtime| runtime.lock());
            package
                .install(&mut self.db, &self.root, now_ms())
                .map_err(refusal)?;
            if card.previous.is_some() {
                self.invalidate_page(&card.id);
                if let Some(set) = set.as_mut() {
                    set.unload(&card.id);
                }
                drop(set);
                state.stop_pointer_if(|request| request.plugin_id == card.id);
            }
            self.failures.remove(&card.id);
        }
        Ok(())
    }

    pub(super) fn remove(&mut self, id: &PluginId, lang: crate::Language) -> Result<()> {
        let removed = install::uninstall_disabled(&mut self.db, &self.root, id)
            .context(lang.text(
                "卸载失败。请重启应用恢复未完成的操作，检查插件目录后重试。",
                "Uninstall failed. Restart the app to recover pending changes, then check the plugin folder and try again.",
            ))?;
        self.retire(id, false);
        let cleanup = super::favorites::Favorites::load(&self.db)
            .and_then(|list| list.forget(&self.db, id.as_str()));
        if let Some(error) = removed.cleanup_error {
            return Err(error).context(lang.text(
                "已卸载。下次启动时会重试清理旧文件。",
                "Plugin uninstalled. Cleanup will be retried at startup.",
            ));
        }
        cleanup.context(lang.text(
            "已卸载，但无法清除收藏记录。",
            "Plugin uninstalled, but the favorite could not be removed.",
        ))
    }
}
