//! OS-owned dialogs must not lend a path or a transferable grant to a guest.
use crate::Workspace;
use gpui::{Context, Global};
use std::sync::Arc;
use synra_host::FileAction;

#[derive(Clone)]
pub struct SystemDialogs {
    pub notifications: Arc<dyn Fn() + Send + Sync>,
    /// Freeze the contents before presenting a system-owned document picker.
    pub save_text: Arc<dyn Fn(String, String) -> Option<bool> + Send + Sync>,
    /// True for success, false for failure, None for cancellation.
    pub export: Arc<dyn Fn(FileAction) -> Option<bool> + Send + Sync>,
}

impl Global for SystemDialogs {}

impl Workspace {
    pub(crate) fn file_action(&mut self, action: FileAction, cx: &mut Context<Self>) {
        let Some(dialogs) = cx.try_global::<SystemDialogs>().cloned() else {
            match action.reveal() {
                Ok(path) => cx.reveal_path(&path),
                Err(error) => self.plugins.error = Some(error.to_string()),
            }
            return;
        };
        let Some(guest) = &mut self.guest else { return };
        if !guest.active || guest.picking || !action.export_current() {
            return;
        }
        guest.picking = true;
        let job = cx
            .background_executor()
            .spawn(async move { (dialogs.export)(action) });
        self.plugins.picker = Some(cx.spawn(async move |weak, cx| {
            let outcome = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.plugins.picker = None;
                let Some(guest) = &mut this.guest else { return };
                guest.picking = false;
                if !guest.active {
                    this.suspend_surface(cx);
                }
                let lang = crate::language::language(cx);
                match outcome {
                    Some(true) => {
                        this.plugins.notice = Some(lang.text("已导出", "Export complete").into())
                    }
                    Some(false) => {
                        this.plugins.error = Some(
                            lang.text(
                                "导出失败，请重新选择位置",
                                "Export failed. Choose another location.",
                            )
                            .into(),
                        )
                    }
                    None => {}
                }
                cx.notify();
            });
        }));
    }
}
