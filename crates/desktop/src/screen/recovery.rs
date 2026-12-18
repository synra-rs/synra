use super::*;
use crate::Source;
use synra_host::Recovery;

impl Workspace {
    pub(super) fn recovery_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ui = current(cx);
        let (title, description, action) = match self.live.recovery {
            Recovery::Clean => return None,
            Recovery::Interrupted { count } => (
                "异常退出",
                format!("有 {count} 次运行未正常结束，可在设置中查看诊断信息。"),
                Some("我知道了"),
            ),
            Recovery::SafeMode => (
                "安全模式",
                "多次异常退出，本次已暂停插件。可先停用可疑插件，再选择下次恢复已启用的插件。"
                    .into(),
                Some("下次启动恢复插件"),
            ),
            Recovery::ResumeOnRestart => (
                "安全模式",
                "本次仍暂停插件。下次启动将加载已启用的插件。".into(),
                None,
            ),
            Recovery::Unavailable => (
                "安全模式",
                "无法读写退出记录，本次已暂停插件。请检查资料目录和可用空间。".into(),
                None,
            ),
        };
        let message = column()
            .flex_1()
            .min_w_0()
            .child(ui.caption(description))
            .when(self.live.ack_failed, |el| {
                el.child(
                    ui.caption("保存失败，请检查磁盘空间和写入权限后重试。")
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
                        el.child(ui.caption("正在保存…"))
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
