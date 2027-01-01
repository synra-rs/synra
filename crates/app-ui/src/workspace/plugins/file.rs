//! Only the system picker produces a path. File and permission checks run off the UI thread.
use super::{Confirmation, Context, PathBuf, PathPromptOptions, Window, Workspace};
use anyhow::{Result, ensure};
use gpui::AsyncApp;
use synra_host::{FileChoice, FileRequest, RequestId};

fn expired_message(lang: synra_host::Language) -> &'static str {
    lang.text(
        "文件选择已过期，请刷新页面后重试",
        "Selection expired. Refresh the page and try again.",
    )
}

async fn choose(
    cx: &mut AsyncApp,
    request: FileRequest,
    shared: Option<crate::handoff::Import>,
    #[cfg(feature = "smoke")] fixture: Option<PathBuf>,
    #[cfg(feature = "smoke")] limit: Option<std::time::Duration>,
) -> Result<Option<FileChoice>> {
    let lang = cx.update(|cx| crate::language::language(cx));
    let dialog = cx
        .background_executor()
        .spawn(async move { request.prepare() })
        .await?;
    if let Some(import) = shared {
        return cx
            .background_executor()
            .spawn(async move {
                let path = super::picked::Picked(import().ok_or_else(|| {
                    anyhow::anyhow!(lang.text("无法读取分享的文件", "Could not read shared file"))
                })?);
                dialog.choose(&path.0).map(Some)
            })
            .await;
    }
    #[cfg(feature = "smoke")]
    if let Some(path) = fixture {
        return cx
            .background_executor()
            .spawn(async move { dialog.choose(&path) })
            .await
            .map(Some);
    }
    let remaining = dialog.remaining();
    #[cfg(feature = "smoke")]
    let remaining = remaining.min(limit.unwrap_or(remaining));
    let expired = || anyhow::anyhow!(expired_message(lang));
    if remaining.is_zero() {
        return Err(expired());
    }
    let timer = cx.background_executor().timer(remaining);
    let picker = cx.update(|cx| {
        cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(lang.text("选择文件", "Choose file").into()),
        })
    });
    // Dropping the GPUI receiver cancels a queued or visible Windows dialog.
    // The host checks the same deadline again before opening the selected path.
    let picked = futures_lite::future::or(
        async move {
            picker
                .await
                .map_err(|_| anyhow::anyhow!(lang.text("文件选择器已关闭", "File picker closed")))?
        },
        async {
            timer.await;
            Err(expired())
        },
    )
    .await?;
    let Some(mut paths): Option<Vec<PathBuf>> = picked else {
        return Ok(None);
    };
    ensure!(
        paths.len() == 1,
        lang.text("请选择一个文件", "Select one file")
    );
    let path = super::picked::Picked(paths.remove(0));
    cx.background_executor()
        .spawn(async move { dialog.choose(&path.0) })
        .await
        .map(Some)
}

impl Workspace {
    pub(super) fn choose_attachment(&mut self, request: FileRequest, cx: &mut Context<Self>) {
        self.accept_selection(request, None, cx);
    }

    pub(crate) fn accept_selection(
        &mut self,
        request: FileRequest,
        shared: Option<crate::handoff::Import>,
        cx: &mut Context<Self>,
    ) {
        self.plugins.error = None;
        if let Some(guest) = &mut self.guest {
            guest.picking = shared.is_none();
        }
        #[cfg(feature = "smoke")]
        let fixture = self.plugins.smoke_selection.take();
        #[cfg(feature = "smoke")]
        let limit = self.plugins.smoke_picker_limit.take();
        self.plugins.page_request = Some(cx.spawn(async move |weak, cx| {
            // A file request has already consumed this activation.
            let choice = choose(
                cx,
                request,
                shared,
                #[cfg(feature = "smoke")]
                fixture,
                #[cfg(feature = "smoke")]
                limit,
            )
            .await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.page_request = None;
                if let Some(guest) = &mut this.guest {
                    guest.picking = false;
                    // A dismissed picker must not revive a hidden page. A
                    // valid selection stays inert until the user confirms.
                    if !guest.active && !matches!(choice, Ok(Some(_))) {
                        this.suspend_surface(cx);
                        return;
                    }
                }
                match choice {
                    Ok(Some(file)) => this.review_attachment(file, cx),
                    Ok(None) => this.refresh_surface(cx),
                    Err(error) => this.plugins.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn review_attachment(&mut self, file: FileChoice, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        let remaining = file.remaining();
        if !self.accepts_file(&file) {
            self.discard_review(cx);
            return;
        }
        self.plugins.file = Some(Confirmation::new(
            file,
            remaining,
            cx,
            move |this, id, cx| {
                if Confirmation::claim(&mut this.plugins.file, id).is_none() {
                    return;
                }
                this.plugins.error = Some(expired_message(lang).into());
                cx.notify();
            },
        ));
    }

    pub(crate) fn resolve_file(
        &mut self,
        id: RequestId,
        send: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if send
            && self
                .plugins
                .file
                .as_ref()
                .is_none_or(|review| review.id != id || !self.accepts_file(&review.value))
        {
            return;
        }
        let Some(file) = Confirmation::claim(&mut self.plugins.file, id) else {
            return;
        };
        self.focus_page(window, cx);
        if send && let Some(page) = self.plugins.surface.as_mut() {
            let request = page.confirm_file(file);
            self.await_surface(request, cx);
        } else {
            self.refresh_surface(cx);
        }
    }
}
