//! Single main-window lifecycle, independent of the host's lifetime.
use gpui::{App, Entity, QuitMode, Window};

use super::*;

impl Desktop {
    pub(super) fn set_mode(&self, enabled: bool, cx: &mut App) {
        self.resident.set(enabled);
        cx.set_quit_mode(if enabled {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        });
    }

    fn controls(&self) -> Controls {
        let hint = match (self.resident.get(), self.entries.shortcut_enabled()) {
            (true, true) => "关闭后留在托盘 · Ctrl + Shift + Space 唤醒",
            (true, false) => "关闭后留在托盘 · 全局快捷键注册失败",
            (false, true) => "托盘不可用 · 关闭窗口将退出",
            (false, false) => "托盘与全局快捷键不可用 · 关窗退出",
        };
        Controls {
            signals: self.signals.clone(),
            hint,
        }
    }

    pub(super) fn close(&self, window: &Window, cx: &mut App) {
        if self.signals.stopping() {
            return;
        }
        if !self.resident.get() {
            self.signals.quit();
            return;
        }
        if self.entries.available() && native::hide(window).is_ok() {
            if let Some(Some(root)) = window.root::<Workspace>() {
                root.update(cx, |view, cx| {
                    view.show_diagnostics(false, cx);
                    view.stop_remote_pointer(cx);
                    view.suspend_surface(cx);
                });
            }
            return;
        }
        // A vanished tray must never strand a hidden window. Keep this one
        // visible and tell the user how the next close will behave.
        self.entries.clear();
        self.set_mode(false, cx);
        if let Some(Some(root)) = window.root::<Workspace>() {
            root.update(cx, |view, cx| {
                view.controls = Some(self.controls());
                cx.notify();
            });
        }
    }

    pub(super) async fn open(
        self: &Rc<Self>,
        workspace: Option<Entity<Workspace>>,
        source: Source,
        cx: &mut AsyncApp,
    ) -> Result<Main> {
        let options = cx.update(|cx| crate::settings(!self.focus, cx));
        let weak = Rc::downgrade(self);
        let controls = self.controls();
        let handle = cx
            .open_window(options, move |window, cx| {
                window.on_window_should_close(cx, move |window, cx| {
                    if let Some(desktop) = weak.upgrade() {
                        desktop.close(window, cx);
                    }
                    false
                });
                if let Some(workspace) = workspace {
                    workspace.update(cx, |view, cx| {
                        view.suspend_surface(cx);
                        view.show_diagnostics(true, cx);
                        view.resume_surface(cx);
                        view.observe_appearance(window, cx);
                        view.focus_page(window, cx);
                    });
                    workspace
                } else {
                    cx.new(|cx| {
                        let mut view = Workspace::new(source, window, cx);
                        view.controls = Some(controls);
                        view
                    })
                }
            })
            .await?;
        if self.focus {
            cx.update(|cx| cx.activate(true));
        }
        Ok(handle)
    }
}
