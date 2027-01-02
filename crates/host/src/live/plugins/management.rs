use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use synra_core::consent;
use synra_protocol::PluginId;
use synra_store::sqlite::now_ms;

use super::{Manager, PluginAction, PluginKey, State};

/// A reviewed package is committed. Recovery uses the new installation's
/// current key, never the consumed review token or superseded grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledInactive {
    Consent,
    Activation,
}

impl std::fmt::Display for InstalledInactive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Consent => "installed but consent failed",
            Self::Activation => "installed but activation failed",
        })
    }
}

impl Manager {
    pub(super) fn apply(&mut self, state: &Arc<State>, action: PluginAction) -> Result<()> {
        use PluginAction::*;
        ensure!(
            !state.plugins_paused
                || matches!(
                    &action,
                    Refresh | Disable(_) | Revoke(_) | Remove(_) | Discard(_)
                ),
            "安全模式下仅可停用、撤销权限或卸载插件"
        );
        match action {
            Review(_) | ReviewReceived(_) => anyhow::bail!("插件包尚未校验"),
            Discard(token) => self.resolve(state, token, false),
            InstallAndEnable(token) => self.install_and_enable(state, token),
            ConsentAndEnable(key, grants) => {
                Self::check_signer(state, &key)?;
                let (id, _, enabled) = self.current(key)?;
                ensure!(!enabled, "请先停用插件，再调整授权");
                self.consent(state, &id, &grants, true)?;
                self.enable(state, &id)
            }
            Install(token) => self.resolve(state, token, true),
            Refresh => {
                self.refresh_sources();
                Ok(())
            }
            AuditRetention { baseline, days } => self.change_retention(baseline, days),
            Favorite(key, selected) => self.favorite(state, key, selected),
            MoveFavorite { key, earlier } => self.move_favorite(state, key, earlier),
            Sources(baseline, next) => self.sources(&baseline, &next),
            Policy(value) => self.policy(value),
            Publisher(request, signer, decision) => {
                let current = state.library.lock().clone();
                ensure!(
                    current.ready
                        && current.publisher_request == request
                        && current.publishers.contains(&signer),
                    "密钥记录已变化，请重新核对"
                );
                self.publisher(state, &signer, decision)
            }
            Consent(key, grants) => {
                let (id, _, enabled) = self.current(key)?;
                ensure!(!enabled, "请先停用插件，再调整授权");
                self.consent(state, &id, &grants, true)
            }
            Revoke(key) => {
                let (id, _, _) = self.current(key)?;
                self.disable(&id, false)?;
                state.stop_pointer_if(|request| request.plugin_id == id);
                self.consent(state, &id, &[], false)
            }
            Enable(key) => {
                Self::check_signer(state, &key)?;
                let (id, approved, enabled) = self.current(key)?;
                ensure!(approved && !enabled, "请先审核并允许运行");
                self.enable(state, &id)
            }
            Reload(key) => {
                let (id, approved, enabled) = self.current(key)?;
                ensure!(approved && enabled, "只能重载已授权并启用的插件");
                self.reload(state, &id)
            }
            Disable(key) => {
                let (id, _, _) = self.current(key)?;
                self.disable(&id, true)?;
                state.stop_pointer_if(|request| request.plugin_id == id);
                Ok(())
            }
            Remove(key) => {
                let (id, _, enabled) = self.current(key)?;
                let lang = state.appearance.language();
                ensure!(
                    !enabled,
                    "{}",
                    lang.text("请先停用再卸载", "Disable the plugin before uninstalling.",)
                );
                self.remove(&id, lang)
            }
        }
    }

    fn check_signer(state: &State, key: &PluginKey) -> Result<()> {
        // Check before writing either consent or enabled status. A rollback
        // changes the revision and would invalidate a pending uninstall.
        let library = state.library.lock();
        let card = library
            .find_by_id(key.id.as_str())
            .filter(|card| card.key == *key)
            .context("插件状态已变化，请重新审核")?;
        if let Some(signer) = &card.signer {
            ensure!(
                !library.fingerprint_revoked(&signer.fingerprint),
                "该签名密钥已被吊销"
            );
        }
        Ok(())
    }

    fn install_and_enable(
        &mut self,
        state: &Arc<State>,
        token: synra_protocol::RequestId,
    ) -> Result<()> {
        // Use only the permissions displayed for this token. Never pick up newly
        // available adapters between review and install, or another package's ID.
        let library = state.library.lock().clone();
        ensure!(
            library.ready && library.review_is_current(token),
            "插件审核已失效"
        );
        let review = library.review.as_ref().context("未找到安装请求")?;
        self.finish_install(state, review)
    }

    pub(super) fn finish_install(
        &mut self,
        state: &Arc<State>,
        review: &super::PackageReview,
    ) -> Result<()> {
        if let Some(fingerprint) = review.fingerprint.as_deref() {
            ensure!(
                !state.library.lock().fingerprint_revoked(fingerprint),
                "该签名密钥已被吊销"
            );
        }
        let mut grants = Vec::new();
        for cap in &review.capabilities {
            if cap.kind == super::CapabilityKind::Unavailable {
                ensure!(cap.optional, "本机缺少必需权限 {}", cap.name);
            } else {
                ensure!(state.supports_plugin_capability(&cap.name), "权限已变化");
                grants.push(cap.name.clone());
            }
        }
        // The manager is the sole writer. No intermediate catalog is published.
        self.resolve(state, review.request, true)?;
        self.consent(state, &review.id, &grants, true)
            .context(InstalledInactive::Consent)?;
        self.enable(state, &review.id)
            .context(InstalledInactive::Activation)
    }

    fn enable(&mut self, state: &Arc<State>, id: &PluginId) -> Result<()> {
        ensure!(
            self.db.set_plugin_enabled(id.as_str(), true, now_ms())?,
            "插件已卸载"
        );
        if let Err(error) = self.activate(state, id) {
            self.failures.insert(id.clone(), error.to_string());
            self.db.set_plugin_enabled(id.as_str(), false, now_ms())?;
            return Err(error);
        }
        self.failures.remove(id);
        Ok(())
    }

    pub(super) fn current(&self, key: PluginKey) -> Result<(PluginId, bool, bool)> {
        let auth = self
            .db
            .plugin_authority(key.id.as_str())?
            .context("插件未安装")?;
        ensure!(key.revision == auth.revision, "插件状态已变化，请重新审核");
        Ok((key.id, auth.trusted, auth.enabled))
    }

    fn consent(
        &mut self,
        state: &State,
        id: &PluginId,
        grants: &[String],
        allow: bool,
    ) -> Result<()> {
        let version = self
            .db
            .active_plugin(id.as_str())?
            .context("没有可用的安装版本")?;
        let cached = self.manifest(id, &version.version)?;
        let decision = consent::decide(&cached.manifest, &cached.text, grants)?;
        ensure!(
            grants
                .iter()
                .all(|name| state.supports_plugin_capability(name)),
            "此版本的宿主尚未实现所选能力"
        );
        // A zero-capability component still needs the operator’s approval to run.
        ensure!(
            self.db.record_plugin_consent(
                id.as_str(),
                &decision.pairs(),
                allow,
                now_ms(),
                decision.digest()
            )?,
            "插件已卸载"
        );
        self.retire(id, false);
        Ok(())
    }

    pub(super) fn disable(&mut self, id: &PluginId, graceful: bool) -> Result<()> {
        ensure!(
            self.db.set_plugin_enabled(id.as_str(), false, now_ms())?,
            "插件已卸载"
        );
        self.retire(id, graceful);
        Ok(())
    }
}
