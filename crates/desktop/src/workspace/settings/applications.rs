//! A file selection only creates a local draft. Persist after a separate click.
use super::*;
use gpui::PathPromptOptions;
use std::path::{Path, PathBuf};
use synra_host::{MAX_APPLICATIONS, PointerPhase, RequestId};

#[derive(Default)]
pub(crate) struct Applications {
    pub candidate: Option<PathBuf>,
    pub file_manager: bool,
    picker: Option<Task<()>>,
}

impl Workspace {
    pub(crate) fn can_edit_applications(&self) -> bool {
        self.page == Page::Settings
            && self.settings.editor.is_none()
            && self.settings.saving.is_none()
            && self.settings.applications.picker.is_none()
            && self.settings.diagnostics.is_none()
            && self.settings.publishers.is_none()
            && self.settings.updates.is_none()
            && !self.settings.system
            && self.palette.is_none()
            && self.live.snapshot.as_ref().is_some_and(|s| {
                s.pointer
                    .as_ref()
                    .is_none_or(|p| p.phase == PointerPhase::Ended)
            })
    }

    pub(crate) fn pick_application(
        &mut self,
        file_manager: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit_applications()
            || self.settings.applications.candidate.is_some()
            || self
                .live
                .snapshot
                .as_ref()
                .is_none_or(|s| s.applications.len() >= MAX_APPLICATIONS)
        {
            return;
        }
        let lang = crate::language::language(cx);
        self.settings.applications.file_manager = file_manager;
        self.settings.error = None;
        self.focus_page(window, cx);
        let files = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if file_manager {
                    lang.text("选择文件管理器 (.exe)", "Choose a file manager (.exe)")
                } else {
                    lang.text("选择本机应用 (.exe)", "Choose a local app (.exe)")
                }
                .into(),
            ),
        });
        self.settings.applications.picker = Some(cx.spawn(async move |weak, cx| {
            let choice = files.await;
            let _ = weak.update(cx, |this, cx| {
                this.settings.applications.picker = None;
                if this.can_edit_applications() {
                    match choice {
                        Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                            this.settings.applications.candidate = paths.pop();
                        }
                        Ok(Ok(None)) => {}
                        _ => {
                            this.settings.error =
                                Some(lang.text("文件选择失败", "File selection failed").into())
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn confirm_application(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit_applications()
            || self.settings.applications.candidate.as_deref() != Some(path)
        {
            return;
        }
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let path = path.to_owned();
        let file_manager = self.settings.applications.file_manager;
        let slot = slot.clone();
        let lang = crate::language::language(cx);
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .and_then(|host| {
                    if file_manager {
                        host.register_file_manager(path).ok()
                    } else {
                        host.register_application(path).ok()
                    }
                })
                .ok_or_else(|| anyhow::anyhow!(lang.text(
                    "登记失败。请检查文件是否可读、名称是否重复，并选择固定磁盘上不超过 512 MiB 的 .exe。",
                    "Could not register. Choose a readable .exe on a fixed drive, up to 512 MiB, with a unique name."
                )))
        });
        self.save_setting(job, window, cx);
    }

    pub(crate) fn remove_application(
        &mut self,
        id: RequestId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit_applications() || self.settings.applications.candidate.is_some() {
            return;
        }
        let Some(entry) = self
            .live
            .snapshot
            .as_ref()
            .and_then(|s| s.applications.iter().find(|a| a.id == id))
        else {
            return;
        };
        self.settings.applications.file_manager = entry.file_manager;
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let slot = slot.clone();
        let lang = crate::language::language(cx);
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .and_then(|host| host.unregister_application(id).ok())
                .ok_or_else(|| {
                    anyhow::anyhow!(lang.text(
                        "无法移除应用，请重试。",
                        "Could not remove the app. Try again."
                    ))
                })
        });
        self.save_setting(job, window, cx);
    }
}
