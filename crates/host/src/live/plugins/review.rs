//! At most one background caller prepares bytes per host. The plugin worker
//! remains available to process control, guest, expiry and revocation commands.
use super::{
    Command, Host, Manager, State,
    packages::{facts, refusal},
};
use crate::live::{TransferState, transfers::IncomingBundle};
use anyhow::{Context, Result, ensure};
use std::path::Path;
use synra_core::install::{PackageSource, ReviewedPackage};
use synra_plugin_host::Backend;
use synra_protocol::RequestId;
use synra_store::{DB_FILE_NAME, SynraDb, sqlite::now_ms};

pub(in crate::live) struct Local {
    package: ReviewedPackage,
    label: String,
    incoming: Option<IncomingBundle>,
}

pub(in crate::live) enum Candidate {
    Local(Box<Local>),
    #[cfg(feature = "registry")]
    Registry(Box<super::download::Download>),
}

impl Host {
    pub(super) fn prepare_review(
        &self,
        prepare: impl FnOnce(&State, &SynraDb, &Backend) -> Result<Candidate>,
    ) -> Result<()> {
        let _slot = self.reviewing.try_lock().context("正在校验插件包")?;
        let state = self
            .running
            .lock()
            .as_ref()
            .context("宿主已停止")?
            .state
            .clone();
        ensure!(
            !state.plugins_paused && !state.stop.is_cancelled(),
            "当前不能审核插件"
        );
        ensure!(
            state.library.lock().review.is_none(),
            "请先处理已有安装请求"
        );
        // Hold the profile lease, never the host lock, while reading the selected file.
        // A read-only connection keeps Wasm compilation outside every shared DB guard.
        let candidate = {
            let db = SynraDb::open_read_only(&state.directory.join(DB_FILE_NAME))?;
            prepare(&state, &db, &state.compiler()?)
        };
        ensure!(!state.stop.is_cancelled(), "宿主已停止");
        let (reply, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Reviewed(candidate, reply))?;
        wait.recv_blocking().context("插件服务已停止")?
    }

    pub(super) fn review_received(&self, id: RequestId) -> Result<()> {
        self.prepare_review(|state, db, backend| {
            let transfers = state.transfers.snapshot();
            let transfer = transfers
                .iter()
                .find(|entry| entry.id == id && entry.status == TransferState::Received)
                .context("未找到已接收的插件包")?;
            let incoming = transfer.bundle.clone().context("该文件不是同步的插件包")?;
            incoming.validate(db)?;
            let path = transfer.saved_path.as_deref().context("未找到插件包")?;
            local(state, db, backend, path, Some((incoming, transfer.total)))
        })
    }
}

pub(super) fn local(
    state: &State,
    db: &SynraDb,
    backend: &Backend,
    path: &Path,
    received: Option<(IncomingBundle, u64)>,
) -> Result<Candidate> {
    ensure!(
        path.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("synra")),
        "请选择 .synra 插件包"
    );
    let scratch = tempfile::Builder::new()
        .prefix(".review-")
        .tempdir_in(&state.directory)?;
    let source = match &received {
        Some((offer, size)) => PackageSource::Received {
            path,
            size: *size,
            digest: &offer.digest,
        },
        None => PackageSource::Manual(path),
    };
    let package = source
        .review(db, backend, scratch.path(), now_ms(), facts())
        .map_err(refusal)?;
    Ok(Candidate::Local(Box::new(Local {
        package,
        label: path.display().to_string(),
        incoming: received.map(|(offer, _)| offer),
    })))
}

impl State {
    pub(in crate::live) fn install_incoming(
        &self,
        id: RequestId,
        path: &Path,
        waiting: &mut dyn FnMut() -> bool,
    ) -> Result<()> {
        let Some(received) = self.transfers.installation(id)? else {
            return Ok(());
        };
        ensure!(
            !self.stop.is_cancelled() && !self.plugins_paused,
            "插件服务不可用"
        );
        let candidate = {
            let db = SynraDb::open_read_only(&self.directory.join(DB_FILE_NAME))?;
            received.0.validate(&db)?;
            local(self, &db, &self.compiler()?, path, Some(received))?
        };
        let review = match &candidate {
            Candidate::Local(local) => {
                let package = &local.package;
                let manifest = package.manifest();
                let offer = local.incoming.as_ref().context("缺少同步信息")?;
                ensure!(
                    manifest.id == offer.id
                        && manifest.version == offer.version
                        && package.previous_version().is_none(),
                    "插件包身份或版本不符"
                );
                let mut grants = Vec::new();
                for cap in super::capabilities::requested(manifest) {
                    if self.supports_plugin_capability(&cap.name) {
                        grants.push(cap.name);
                    } else {
                        ensure!(cap.optional, "缺少必需权限");
                    }
                }
                crate::InstallReview {
                    publisher: manifest.publisher.id.clone(),
                    fingerprint: package.fingerprint().map(str::to_owned),
                    grants,
                }
            }
            #[cfg(feature = "registry")]
            Candidate::Registry(_) => anyhow::bail!("同步来源无效"),
        };
        self.transfers.review_install(id, review, waiting)?;
        let (reply, wait) = async_channel::bounded(1);
        let commands = self.plugin_commands.upgrade().context("插件服务已停止")?;
        commands
            .try_send(Command::SyncInstall(id, candidate, reply))
            .map_err(|_| anyhow::anyhow!("插件服务繁忙"))?;
        // A queued command may never run if shutdown wins. Do not hold the
        // listener open waiting for a reply while the host joins its workers.
        futures_lite::future::block_on(futures_lite::future::or(
            async { wait.recv().await.context("插件服务已停止")? },
            async {
                commands.closed().await;
                anyhow::bail!("插件服务已停止")
            },
        ))
    }
}

impl Manager {
    pub(super) fn accept_sync(
        &mut self,
        state: &std::sync::Arc<State>,
        id: RequestId,
        candidate: Candidate,
    ) -> Result<()> {
        ensure!(
            !state.plugins_paused && !state.stop.is_cancelled(),
            "插件服务不可用"
        );
        let confirmed = state
            .transfers
            .confirmed_grants(id)
            .context("安装未获确认")?;
        self.engine(state)?;
        self.present_candidate(candidate, state.renderer())?;
        let result = (|| {
            let (review, _) = self.pending.as_ref().context("插件包未通过审核")?;
            ensure!(
                review.incoming.is_some() && review.previous.is_none(),
                "不能覆盖已有插件"
            );
            let mut review = review.clone();
            for cap in &mut review.capabilities {
                if !confirmed.grants.contains(&cap.name) {
                    cap.kind = super::CapabilityKind::Unavailable;
                }
            }
            self.finish_install(state, &review)
        })();
        self.pending = None;
        result
    }

    pub(super) fn present_candidate(
        &mut self,
        candidate: Candidate,
        renderer: super::renderer::Renderer,
    ) -> Result<()> {
        ensure!(self.pending.is_none(), "请先处理已有安装请求");
        match candidate {
            Candidate::Local(local) => {
                let Local {
                    package,
                    label,
                    incoming,
                } = *local;
                if let Some(offer) = &incoming {
                    offer.validate(&self.db)?;
                }
                self.present(package, label, incoming, None, renderer)
            }
            #[cfg(feature = "registry")]
            Candidate::Registry(download) => self.review_download(*download, renderer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostConfig, Network, PluginAction};
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn blocked_review_allows_commands_but_refuses_another_review() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = Host::start(HostConfig {
            directory: root.path().to_owned(),
            network: Network::Loopback,
            display_name: None,
        })?;
        let (entered, ready) = mpsc::channel();
        let (release, hold) = mpsc::channel();
        std::thread::scope(|scope| -> Result<()> {
            let host = &host;
            let worker = scope.spawn(move || {
                host.prepare_review(|_, _, _| {
                    entered.send(())?;
                    hold.recv_timeout(Duration::from_secs(10))?;
                    anyhow::bail!("test refusal")
                })
            });
            ready.recv_timeout(Duration::from_secs(10))?;
            host.manage_plugin(PluginAction::Refresh)?;
            let second = host.manage_plugin(PluginAction::Review("other.synra".into()));
            assert!(second.unwrap_err().to_string().contains("正在校验"));
            release.send(())?;
            assert_eq!(
                worker.join().unwrap().unwrap_err().to_string(),
                "test refusal"
            );
            assert!(host.snapshot().plugins.review.is_none());
            Ok(())
        })
    }
}
