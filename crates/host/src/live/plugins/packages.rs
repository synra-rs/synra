//! Review, commit and remove packages while the runtime is stopped for this plugin.
use super::{Manager, PackageReview, State, catalog::requested};
use anyhow::{Context, Result, bail, ensure};
use std::{fs, path::PathBuf, sync::Arc};
use synra_core::install;
use synra_plugin_host::verify::HostFacts;
use synra_protocol::{PluginId, RequestId};
use synra_store::sqlite::now_ms;

fn refusal(reason: install::InstallRefusal) -> anyhow::Error {
    if reason.stage == "runtime" {
        return anyhow::anyhow!("仅支持纯 Wasm 组件，请移除旧版 Web 界面后重新打包");
    }
    anyhow::anyhow!(
        "插件包校验或写入失败 · {} · {}",
        reason.stage,
        reason.reason
    )
}

impl Manager {
    pub(super) fn review(&mut self, state: &Arc<State>, path: PathBuf) -> Result<()> {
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
        let facts = HostFacts {
            wit: synra_plugin_host::host_world(),
            platform: "desktop".into(),
            has_network: false,
            actions: Vec::new(),
        };
        let package =
            install::review_package(&self.db, &backend, &path, scratch.path(), now_ms(), facts)
                .map_err(refusal)?;
        let manifest = package.manifest();
        ensure!(
            !self
                .db
                .plugin_authority(manifest.id.as_str())?
                .is_some_and(|a| a.enabled),
            "请先停用已安装的版本再升级"
        );
        let card = PackageReview {
            request: RequestId::new(),
            source: path,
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
        if moved {
            synra_store::remove_tree(self.root.parent().context("资料目录不可用")?, &trash)
                .context("已卸载，旧文件清理失败")?;
        }
        Ok(())
    }
}
