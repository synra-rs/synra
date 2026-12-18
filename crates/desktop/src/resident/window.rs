//! Single main-window lifecycle, independent of the host's lifetime.
use gpui::{App, Entity, QuitMode, Window};

use super::*;

impl Controls {
    pub(crate) fn check_tray(&mut self, cx: &mut App) {
        if let Some(desktop) = self.desktop.upgrade()
            && self.tray
            && !desktop.entries.available()
        {
            desktop.entries.clear();
            desktop.set_mode(false, cx);
            self.tray = false;
        }
    }

    pub(crate) fn retry_tray(&mut self, cx: &mut App) {
        if let Some(desktop) = self.desktop.upgrade()
            && !self.tray
            && !self.signals.stopping()
        {
            self.tray = desktop.entries.rebuild().is_ok();
            desktop.set_mode(self.tray, cx);
        }
    }

    pub(crate) fn retry_shortcut(&mut self) {
        if let Some(desktop) = self.desktop.upgrade()
            && !self.signals.stopping()
        {
            desktop.entries.register_shortcut();
            self.shortcut = desktop.entries.shortcut_enabled();
        }
    }

    pub(crate) fn hint(&self, lang: synra_host::Language) -> &'static str {
        match (self.tray, self.shortcut) {
            (true, true) => lang.text(
                "关闭后留在托盘 · Ctrl + Shift + Space 唤醒",
                "Close to tray · Ctrl + Shift + Space to show",
            ),
            (true, false) => lang.text(
                "关闭后留在托盘 · 全局快捷键注册失败",
                "Close to tray · Shortcut unavailable",
            ),
            (false, true) => lang.text(
                "托盘不可用 · 关闭窗口将退出",
                "Tray unavailable · Closing quits Synra",
            ),
            (false, false) => lang.text(
                "托盘与全局快捷键不可用 · 关窗退出",
                "Tray and shortcut unavailable · Closing quits Synra",
            ),
        }
    }
}
impl Desktop {
    pub(super) fn set_mode(&self, enabled: bool, cx: &mut App) {
        self.resident.set(enabled);
        cx.set_quit_mode(if enabled {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        });
    }

    fn controls(self: &Rc<Self>) -> Controls {
        Controls {
            signals: self.signals.clone(),
            desktop: Rc::downgrade(self),
            tray: self.resident.get(),
            shortcut: self.entries.shortcut_enabled(),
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
                if let Some(controls) = &mut view.controls {
                    controls.tray = false;
                }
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
                        view.controls = Some(controls);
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
