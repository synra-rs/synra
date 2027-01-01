//! Keep external requests separate from navigation. Never replace a
//! pending decision, or jump pages while another operation is in flight.
use super::*;
use crate::{
    Source,
    opening::{Open, Target},
};
mod device;
mod share;
use synra_host::RequestId;

impl Workspace {
    fn stopping(&self) -> bool {
        #[cfg(windows)]
        {
            self.controls.as_ref().is_some_and(|c| c.signals.stopping())
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    #[cfg(windows)]
    pub(super) fn drop_package(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        self.drop_error = match paths {
            [path] => Open::new(path)
                .and_then(|open| slot.opens.admit(open))
                .err()
                .map(|e| e.to_string()),
            _ => Some(
                lang.text(
                    "请一次拖入一个 .synra 插件包",
                    "Drop one .synra package at a time.",
                )
                .into(),
            ),
        };
        self.refresh_open(cx);
        cx.notify();
    }

    fn external_request(&self) -> Option<Open> {
        let Source::Live(_, slot) = &self.source else {
            return None;
        };
        slot.opens.peek()
    }

    pub(crate) fn refresh_open(&mut self, cx: &mut Context<Self>) {
        let pending = self.external_request();
        if self.open_timer.as_ref().map(|(id, _)| *id) == pending.as_ref().map(|p| p.id) {
            return;
        }
        self.expanded_share = None;
        self.open_timer = pending.map(|p| {
            let timer = cx.background_executor().timer(p.remaining());
            let wait = cx.spawn(async move |weak, cx| {
                timer.await;
                let _ = weak.update(cx, |this, cx| {
                    this.open_timer = None;
                    this.refresh_open(cx);
                    cx.notify();
                });
            });
            (p.id, wait)
        });
        cx.notify();
    }

    pub(crate) fn ready_for_package(&self) -> bool {
        !self.live.recovery.plugins_paused()
            && self.settings.editor.is_none()
            && !self.plugins.busy()
            && self.plugins.confirm.is_none()
            && self.plugins.draft.is_none()
            && self.plugins.file.is_none()
            && self.plugins.sync.is_none()
            && self.plugins.choosing.is_none()
            && self.live.confirm.is_none()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.review.is_none() && s.pairing.is_none())
            && !self.stopping()
    }

    pub(crate) fn resolve_open(
        &mut self,
        id: RequestId,
        review: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if review
            && (!self.ready_for_package()
                || self
                    .external_request()
                    .is_none_or(|p| p.id != id || !matches!(p.target, Target::Package(_))))
        {
            return;
        }
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let pending = slot.opens.take(id);
        self.refresh_open(cx);
        if review
            && let Some(Open {
                target: Target::Package(package),
                ..
            }) = pending
        {
            self.navigate(Page::Plugins, window, cx);
            self.focus_page(window, cx);
            self.review_plugin(package, cx);
        }
    }

    #[cfg(windows)]
    pub(super) fn drop_warning(&self, cx: &mut Context<Self>) -> Option<Div> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        self.drop_error.as_ref()?;
        Some(
            row()
                .gap(px(12.))
                .py(px(10.))
                .child(ui.status(lang.text("无法打开", "Cannot open"), Tone::Warning))
                .child(
                    ui.button(
                        "dismiss-drop",
                        lang.text("关闭", "Close"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.drop_error = None;
                        cx.notify();
                    })),
                ),
        )
    }

    pub(super) fn open_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let open = self.external_request()?;
        let id = open.id;
        let path = match open.target {
            Target::Package(path) => path,
            Target::Device(device) => return Some(self.device_banner(id, device, cx)),
            Target::Share(content) => return Some(self.link_banner(id, Some(content), cx)),
            Target::UnknownLink => return Some(self.link_banner(id, None, cx)),
        };
        let file = path.file_name()?.to_string_lossy().into_owned();
        let folder = path.parent()?.display().to_string();
        let package = column()
            .flex_1()
            .min_w_0()
            .child(ui.text(file).truncate())
            .child(ui.caption(folder).truncate());
        let ready = self.ready_for_package();
        let review = ui
            .button(
                format!("open-review-{id}"),
                if ready {
                    lang.text("查看并审核", "Review")
                } else if self.live.recovery.plugins_paused() {
                    lang.text("安全模式已暂停审核", "Paused in safe mode")
                } else {
                    lang.text("等待处理", "Waiting")
                },
                if ready {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Disabled
                },
            )
            .when(ready, |button| {
                button.on_click(cx.listener(move |this, _, w, cx| {
                    this.resolve_open(id, true, w, cx);
                }))
            });
        Some(
            row()
                .gap(px(12.))
                .py(px(10.))
                .child(ui.status(lang.text("打开插件包", "Open package"), Tone::Accent))
                .child(package)
                .child(
                    ui.button(
                        format!("open-dismiss-{id}"),
                        lang.text("忽略", "Dismiss"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.resolve_open(id, false, w, cx)),
                    ),
                )
                .child(review),
        )
    }
}
