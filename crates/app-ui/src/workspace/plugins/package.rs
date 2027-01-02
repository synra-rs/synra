//! Command replies and plugin snapshots are delivered by different tasks.
//! Keep a completed review inert until the catalog stops showing that request.
use super::{Context, PluginAction, Window, Workspace};
use synra_host::{PluginLibrary, RequestId};

pub(super) fn install_error(error: anyhow::Error, lang: synra_host::Language) -> anyhow::Error {
    use synra_host::InstalledInactive;
    let Some(stage) = error.downcast_ref::<InstalledInactive>().copied() else {
        return anyhow::Error::msg(lang.text(
            "未能安装，请检查插件状态、来源和必需权限。",
            "Installation failed. Check plugin status, source and required permissions.",
        ));
    };
    let message = match stage {
        InstalledInactive::Consent => lang.text(
            "已安装，授权未完成。请在插件详情中重新审核权限并启用。",
            "Installed. Review permissions in plugin details and enable again.",
        ),
        InstalledInactive::Activation => lang.text(
            "已安装并授权，启动失败。请检查插件详情并重试启用。",
            "Installed and approved. Check plugin details and retry activation.",
        ),
    };
    // Retain only the stage for navigation. Internal errors may contain local paths.
    anyhow::Error::msg(stage).context(message)
}

pub(super) struct Resolution {
    request: RequestId,
    installed: Option<String>,
}

impl Workspace {
    pub(super) fn plugin_failure(
        &mut self,
        error: anyhow::Error,
        resolution: Option<Resolution>,
        cx: &mut Context<Self>,
    ) {
        if error.is::<synra_host::InstalledInactive>() {
            if let Some(decision) = resolution {
                self.package_resolved(decision, cx);
            }
            self.plugins.error = Some(error.to_string());
        } else {
            self.plugins.error = Some(format!("{error:#}"));
        }
    }

    pub(crate) fn cancel_package_review(
        &mut self,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(review) = self
            .live
            .snapshot
            .as_ref()
            .and_then(|s| s.plugins.review.as_ref())
        else {
            return false;
        };
        if !held && !self.plugins.busy() {
            let request = review.request;
            self.focus_page(window, cx);
            self.plugin_command(PluginAction::Discard(request), cx);
        }
        true
    }

    pub(super) fn package_decision(&self, request: RequestId, install: bool) -> Option<Resolution> {
        let library = &self.live.snapshot.as_ref()?.plugins;
        let review = library.review.as_ref()?;
        if review.request != request || (install && !library.review_is_current(request)) {
            return None;
        }
        Some(Resolution {
            request,
            installed: install.then(|| review.id.to_string()),
        })
    }

    pub(super) fn package_resolved(&mut self, decision: Resolution, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.live.snapshot.clone() {
            self.plugins.resolved = Some(decision);
            self.follow_package_review(&snapshot.plugins, cx);
        }
    }

    pub(crate) fn follow_package_review(
        &mut self,
        library: &PluginLibrary,
        cx: &mut Context<Self>,
    ) {
        let Some(decision) = self.plugins.resolved.take() else {
            return;
        };
        if let Some(review) = &library.review {
            if review.request == decision.request {
                self.plugins.resolved = Some(decision);
            }
            return;
        }
        // A rejected or cancelled install must leave both searches intact.
        // A later uninstall or navigation elsewhere takes precedence.
        if self.page == crate::workspace::Page::Plugins
            && let Some(id) = decision.installed
            && library.find_by_id(&id).is_some()
        {
            self.plugins.show_installed();
            self.installed.reveal(id, cx);
        }
    }
}
