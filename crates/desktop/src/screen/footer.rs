use super::*;

impl Workspace {
    pub(super) fn footer(&self, ui: &Palette, lang: synra_host::Language) -> Div {
        let help = if self.preview.is_some() {
            lang.text("Esc  返回设备", "Esc  Devices")
        } else if self.page == Page::Home {
            lang.text(
                "Ctrl + 2  查看设备      Ctrl + 3  管理插件",
                "Ctrl + 2  Devices      Ctrl + 3  Plugins",
            )
        } else if self.plugins.choosing.is_some() {
            lang.text(
                "Tab  切换控件      Esc  取消同步",
                "Tab  Next control      Esc  Cancel sync",
            )
        } else if self.plugins.file.is_some() {
            lang.text(
                "Tab  切换控件      Esc  取消发送",
                "Tab  Next control      Esc  Cancel send",
            )
        } else if self.plugins.inspection.as_ref().is_some_and(|p| p.confirm) {
            lang.text("Esc  取消清空", "Esc  Cancel clearing")
        } else if self.plugins.surface.is_some() || self.plugins.inspection.is_some() {
            lang.text(
                "Tab  切换控件      Esc  返回插件详情",
                "Tab  Next control      Esc  Plugin details",
            )
        } else if self.settings.diagnostics.is_some() {
            lang.text(
                "Ctrl + F  搜索事件      Esc  返回设置",
                "Ctrl + F  Find events      Esc  Settings",
            )
        } else if let Some(updates) = &self.settings.updates
            && updates.editor.is_none()
        {
            if updates.returns_to_plugins() {
                lang.text("Esc  返回插件", "Esc  Back to plugins")
            } else {
                lang.text("Esc  返回设置", "Esc  Back to settings")
            }
        } else if self.page == Page::Settings {
            lang.text(
                "Ctrl + S  保存设置      Ctrl + 1  首页",
                "Ctrl + S  Save settings      Ctrl + 1  Home",
            )
        } else if self.page == Page::Plugins {
            lang.text(
                "Ctrl + 1  首页      Esc  取消编辑",
                "Ctrl + 1  Home      Esc  Cancel edit",
            )
        } else {
            lang.text(
                "Ctrl + F  搜索      ↑ ↓  切换设备",
                "Ctrl + F  Search      ↑ ↓  Select device",
            )
        };
        #[cfg(windows)]
        let help = self
            .controls
            .as_ref()
            .map_or(help, |controls| controls.hint(lang));
        let notice = self
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.notice)
            .map(|event| event.describe_in(lang).message);
        let footer = row()
            .h(px(48.))
            .flex_none()
            .gap(px(16.))
            .child(ui.caption(help).flex_none())
            .child(div().flex_1())
            .child(
                ui.caption(
                    notice.unwrap_or_else(|| lang.text("Tab  切换焦点", "Tab  Next control")),
                )
                .min_w_0()
                .truncate(),
            );
        #[cfg(windows)]
        let footer = footer.when_some(self.controls.as_ref(), |footer, controls| {
            let signals = controls.signals.clone();
            footer.child(
                ui.button(
                    "quit",
                    lang.text("退出 Synra", "Quit Synra"),
                    ButtonStyle::Quiet,
                )
                .flex_none()
                .on_click(move |_, _, _| signals.quit()),
            )
        });
        footer
    }
}
