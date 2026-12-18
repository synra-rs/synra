use super::*;

impl Workspace {
    pub(super) fn footer(&self, ui: &Palette) -> Div {
        let help = if self.preview.is_some() {
            "Esc  返回设备"
        } else if self.page == Page::Home {
            "Ctrl + 2  查看设备      Ctrl + 3  管理插件"
        } else if self.plugins.choosing.is_some() {
            "Tab  切换控件      Esc  取消同步"
        } else if self.plugins.file.is_some() {
            "Tab  切换控件      Esc  取消发送"
        } else if self.plugins.surface.is_some() {
            "Tab  切换控件      Esc  返回插件详情"
        } else if self.settings.diagnostics.is_some() {
            "Ctrl + F  搜索事件      Esc  返回设置"
        } else if self.page == Page::Settings {
            "Ctrl + S  保存名称      Ctrl + 1  首页"
        } else if self.page == Page::Plugins {
            "Ctrl + 1  首页      Esc  取消编辑"
        } else {
            "Ctrl + F  搜索      ↑ ↓  切换设备"
        };
        #[cfg(windows)]
        let help = self
            .controls
            .as_ref()
            .map_or(help, |controls| controls.hint);
        let notice = self
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.notice.clone());
        let footer = row()
            .h(px(48.))
            .flex_none()
            .gap(px(16.))
            .child(ui.caption(help).flex_none())
            .child(div().flex_1())
            .child(
                ui.caption(notice.unwrap_or_else(|| "Tab  切换焦点".into()))
                    .min_w_0()
                    .truncate(),
            );
        #[cfg(windows)]
        let footer = footer.when_some(self.controls.as_ref(), |footer, controls| {
            let signals = controls.signals.clone();
            footer.child(
                ui.button("quit", "退出 Synra", ButtonStyle::Quiet)
                    .flex_none()
                    .on_click(move |_, _, _| signals.quit()),
            )
        });
        footer
    }
}
