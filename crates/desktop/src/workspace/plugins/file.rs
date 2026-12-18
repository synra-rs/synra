//! Only the system picker produces a path. File and permission checks run off the UI thread.
use super::{Context, PathBuf, PathPromptOptions, Workspace};
use anyhow::{Result, ensure};
use gpui::AsyncApp;
use synra_host::{FileChoice, FileRequest};

async fn choose(
    cx: &mut AsyncApp,
    request: FileRequest,
    #[cfg(feature = "smoke")] fixture: Option<PathBuf>,
) -> Result<Option<FileChoice>> {
    let lang = cx.update(|cx| crate::language::language(cx));
    let dialog = cx
        .background_executor()
        .spawn(async move { request.prepare() })
        .await?;
    #[cfg(feature = "smoke")]
    if let Some(path) = fixture {
        return cx
            .background_executor()
            .spawn(async move { dialog.choose(&path) })
            .await
            .map(Some);
    }
    let picker = cx.update(|cx| {
        cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(lang.text("选择文件", "Choose file").into()),
        })
    });
    let Some(mut paths): Option<Vec<PathBuf>> = picker
        .await
        .map_err(|_| anyhow::anyhow!(lang.text("文件选择器已关闭", "File picker closed")))??
    else {
        return Ok(None);
    };
    ensure!(
        paths.len() == 1,
        lang.text("请选择一个文件", "Select one file")
    );
    let path = paths.remove(0);
    cx.background_executor()
        .spawn(async move { dialog.choose(&path) })
        .await
        .map(Some)
}

impl Workspace {
    pub(super) fn choose_attachment(&mut self, request: FileRequest, cx: &mut Context<Self>) {
        self.plugins.error = None;
        #[cfg(feature = "smoke")]
        let fixture = self.plugins.smoke_selection.take();
        self.plugins.page_request = Some(cx.spawn(async move |weak, cx| {
            let choice = choose(
                cx,
                request,
                #[cfg(feature = "smoke")]
                fixture,
            )
            .await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.page_request = None;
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
        let timeout = cx.background_executor().timer(file.remaining());
        self.plugins.file = Some(file);
        self.plugins.file_expiry = Some(cx.spawn(async move |weak, cx| {
            timeout.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.file = None;
                this.plugins.error = Some(
                    lang.text(
                        "文件选择已过期，请刷新页面后重试",
                        "Selection expired. Refresh the page and try again.",
                    )
                    .into(),
                );
                cx.notify();
            });
        }));
    }

    pub(crate) fn resolve_file(&mut self, send: bool, cx: &mut Context<Self>) {
        self.plugins.file_expiry = None;
        let Some(file) = self.plugins.file.take() else {
            return;
        };
        if send && let Some(page) = self.plugins.surface.as_mut() {
            let request = page.confirm_file(file);
            self.await_surface(request, cx);
        } else {
            self.refresh_surface(cx);
        }
    }
}
