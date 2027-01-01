use std::{collections::BTreeSet, path::PathBuf};

use gpui::{Context, PathPromptOptions, Task, Window};
use synra_host::{PluginAction, PluginKey};

use super::{Source, Workspace};
mod audit;
pub(crate) use audit::{AuditAction, Inspection};
mod confirmation;
use confirmation::Confirmation;
mod discovery;
mod download;
mod file;
mod observe;
mod package;
mod picked;
mod review;
use package::Resolution;
mod surface;
mod sync;

#[derive(Default)]
pub(crate) struct Panel {
    pub pending_open: bool,
    pub scroll: gpui::ScrollHandle,
    pub inspection: Option<Inspection>,
    pub download: Option<download::Pending>,
    pub discover: Option<discovery::Browser>,
    pub editors: crate::renderer::Editors,
    pub surface: Option<synra_host::PluginPage>,
    pub file: Option<Confirmation<synra_host::FileChoice>>,
    #[cfg(feature = "smoke")]
    pub smoke_selection: Option<PathBuf>,
    #[cfg(feature = "smoke")]
    pub smoke_picker_limit: Option<std::time::Duration>,
    page_request: Option<Task<()>>,
    page_watch: Option<Task<()>>,
    deferred_refresh: bool,
    pub draft: Option<(PluginKey, BTreeSet<String>)>,
    pub confirm: Option<PluginAction>,
    pub choosing: Option<PluginKey>,
    pub sync: Option<Confirmation<synra_host::PluginSyncPlan>>,
    pub notice: Option<String>,
    planning: Option<(synra_host::DeviceId, Task<()>)>,
    pub error: Option<String>,
    pub(crate) picker: Option<Task<()>>,
    command: Option<Task<()>>,
    resolved: Option<Resolution>,
}

impl Panel {
    pub fn outgoing_scroll(&self) -> Option<&gpui::ScrollHandle> {
        self.file
            .as_ref()
            .map(|review| &review.scroll)
            .or_else(|| self.sync.as_ref().map(|review| &review.scroll))
    }

    pub fn discovering(&self) -> bool {
        self.discover.as_ref().is_some_and(|b| b.open)
    }

    pub fn show_installed(&mut self) {
        if let Some(browser) = &mut self.discover {
            browser.open = false;
        }
    }

    pub fn clear_draft(&mut self) {
        self.pending_open = false;
        self.inspection = None;
        self.editors.clear();
        self.clear_sync();
        self.page_watch = None;
        self.deferred_refresh = false;
        self.page_request = None;
        self.file = None;
        self.surface = None;
        self.draft = None;
        self.confirm = None;
        self.notice = None;
    }

    fn clear_sync(&mut self) {
        self.planning = None;
        self.sync = None;
        self.choosing = None;
    }

    pub fn busy(&self) -> bool {
        self.command.is_some()
            || self.resolved.is_some()
            || self.download.is_some()
            || self.picker.is_some()
            || self.planning.is_some()
            || self.page_request.is_some()
    }
}

impl Workspace {
    pub(crate) fn choose_plugin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        if self.plugins.busy() {
            return;
        }
        self.focus_page(window, cx);
        self.plugins.clear_draft();
        self.plugins.error = None;
        let files = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                lang.text("选择 .synra 插件包", "Choose a .synra package")
                    .into(),
            ),
        });
        self.plugins.picker = Some(cx.spawn(async move |weak, cx| {
            let result = files.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.picker = None;
                match result {
                    Ok(Ok(Some(mut files))) => {
                        if let Some(file) = files.pop() {
                            this.review_selection(Box::new(move || Some(file)), cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.plugins.error = Some(
                            lang.text("无法打开文件选择器", "Could not open the file picker")
                                .into(),
                        )
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn review_selection(
        &mut self,
        import: crate::handoff::Import,
        cx: &mut Context<Self>,
    ) {
        let lang = crate::language::language(cx);
        self.plugin_job(
            move |host| {
                let copy = picked::Picked(import().ok_or_else(|| {
                    anyhow::anyhow!(lang.text("无法读取插件包", "Cannot read package"))
                })?);
                host.manage_plugin(PluginAction::Review(copy.0.clone()))?;
                Ok(None)
            },
            None,
            cx,
        );
    }

    pub(crate) fn review_plugin(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.plugin_command(PluginAction::Review(path), cx);
    }

    pub(crate) fn plugin_command(&mut self, action: PluginAction, cx: &mut Context<Self>) {
        if self.plugins.busy() {
            return;
        }
        let resolution = match action {
            PluginAction::InstallAndEnable(token) | PluginAction::Discard(token) => {
                let Some(decision) = self
                    .package_decision(token, matches!(action, PluginAction::InstallAndEnable(_)))
                else {
                    return;
                };
                Some(decision)
            }
            _ => None,
        };
        let success = matches!(action, PluginAction::Reload(_)).then(|| {
            crate::language::language(cx)
                .text("插件已重载", "Plugin reloaded")
                .to_owned()
        });
        let lang = crate::language::language(cx);
        self.plugin_job(
            move |host| {
                let installing = matches!(action, PluginAction::InstallAndEnable(_));
                let removing = matches!(action, PluginAction::Remove(_));
                host.manage_plugin(action).map_err(|error| {
                    if installing {
                        anyhow::Error::msg(lang.text(
                            "未能完成安装或启用，请检查插件状态、来源和必需权限。",
                            "Could not install or enable. Check plugin status, source and required permissions.",
                        ))
                    } else if removing {
                        // The outer error distinguishes retryable failures from
                        // cleanup after a committed uninstall. Keep I/O details off the page.
                        anyhow::Error::msg(error.to_string())
                    } else {
                        error
                    }
                })?;
                Ok(success)
            },
            resolution,
            cx,
        );
    }

    pub(crate) fn review_update(
        &mut self,
        key: PluginKey,
        status: synra_host::UpdateStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plugins.busy()
            || self.settings.source_edit().is_some()
            || self.live.recovery.plugins_paused()
        {
            return;
        }
        self.navigate(super::Page::Plugins, window, cx);
        if self.page != super::Page::Plugins {
            return;
        }
        self.plugins.show_installed();
        self.installed.reveal(key.id.to_string(), cx);
        let lang = crate::language::language(cx);
        let message = lang.text(
            "下载或校验失败。请核对来源、签名与版本，再重新检查更新。",
            "Download or verification failed. Check the source, signature and version.",
        );
        self.download_package(
            key.id.to_string(),
            message,
            move |host, ticket| host.review_plugin_update(key, &status, ticket),
            cx,
        );
    }

    fn plugin_job(
        &mut self,
        run: impl FnOnce(&synra_host::Host) -> anyhow::Result<Option<String>> + Send + 'static,
        resolution: Option<Resolution>,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let lang = crate::language::language(cx);
        self.plugins.clear_draft();
        self.plugins.error = None;
        let slot = slot.clone();
        // Plugin compilation must not suppress pairing or transfer decisions.
        let job = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| {
                anyhow::anyhow!(lang.text("宿主尚未启动", "Host has not started"))
            })?;
            run(host)
        });
        self.plugins.command = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.command = None;
                if this
                    .plugins
                    .download
                    .take()
                    .is_some_and(|d| d.ticket.cancelled())
                {
                    this.plugins.notice = Some(
                        crate::language::language(cx)
                            .text("下载已取消", "Download cancelled")
                            .into(),
                    );
                } else {
                    match result {
                        Ok(notice) => {
                            this.plugins.notice = notice;
                            if let Some(decision) = resolution {
                                this.package_resolved(decision, cx);
                            }
                        }
                        Err(error) => this.plugins.error = Some(format!("{error:#}")),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
