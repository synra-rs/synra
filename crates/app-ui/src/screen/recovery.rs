use super::*;
use crate::Source;
use synra_host::Recovery;

impl Workspace {
    pub(super) fn recovery_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let (title, description, action) = match self.live.recovery {
            Recovery::Clean => return None,
            Recovery::Interrupted { count } => (
                lang.text("异常退出", "Interrupted"),
                crate::localized!(lang, "有 {count} 次运行未正常结束，可在设置中查看诊断信息。", "Unfinished sessions · {count}. See diagnostics in Settings."),
                Some(lang.text("我知道了", "Dismiss")),
            ),
            Recovery::SafeMode => (
                lang.text("安全模式", "Safe mode"),
                lang.text("多次异常退出，本次已暂停插件。可先停用可疑插件，再选择下次恢复已启用的插件。", "Repeated interruptions paused all plugins. Disable any suspect plugins before restoring the others.")
                    .into(),
                Some(lang.text("下次启动恢复插件", "Restore on next launch")),
            ),
            Recovery::ResumeOnRestart => (
                lang.text("安全模式", "Safe mode"),
                lang.text("本次仍暂停插件。下次启动将加载已启用的插件。", "Plugins stay paused until restart. Enabled plugins will load on the next launch.").into(),
                None,
            ),
            Recovery::Unavailable => (
                lang.text("安全模式", "Safe mode"),
                lang.text("无法读写退出记录，本次已暂停插件。请检查资料目录和可用空间。", "Cannot read or write the session record. Plugins are paused. Check profile access and disk space.").into(),
                None,
            ),
        };
        let message = column()
            .flex_1()
            .min_w_0()
            .child(ui.caption(description))
            .when(self.live.ack_failed, |el| {
                el.child(
                    ui.caption(lang.text(
                        "保存失败，请检查磁盘空间和写入权限后重试。",
                        "Could not save. Check disk space and write access, then try again.",
                    ))
                    .text_color(rgb(ui.danger)),
                )
            });
        Some(
            row()
                .flex_none()
                .gap(px(12.))
                .pb(px(10.))
                .child(ui.status(title, Tone::Warning))
                .child(message)
                .when_some(action, |el, label| {
                    if self.live.acknowledging.is_some() {
                        el.child(ui.caption(lang.text("正在保存…", "Saving…")))
                    } else {
                        el.child(
                            ui.button("acknowledge-exit", label, ButtonStyle::Quiet)
                                .on_click(cx.listener(|this, _, _, cx| this.acknowledge_exit(cx))),
                        )
                    }
                }),
        )
    }

    pub(crate) fn acknowledge_exit(&mut self, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if self.live.acknowledging.is_some() {
            return;
        }
        self.live.ack_failed = false;
        let slot = slot.clone();
        let save = cx
            .background_executor()
            .spawn(async move { slot.acknowledge_exit() });
        self.live.acknowledging = Some(cx.spawn(async move |weak, cx| {
            let result = save.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.acknowledging = None;
                match result {
                    Ok(status) => this.live.recovery = status,
                    Err(_) => this.live.ack_failed = true,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
