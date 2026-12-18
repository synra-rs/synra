//! Trusted controls stay visible outside guest content on every page.
use super::*;
use synra_host::{PointerAction, PointerPhase, PointerSession};

impl Workspace {
    fn pointer_session(&self) -> Option<&PointerSession> {
        self.live
            .snapshot
            .as_ref()?
            .pointer
            .as_ref()
            .filter(|p| p.phase != PointerPhase::Ended)
    }

    /// Stop must not wait for an unrelated scan, pairing or transfer decision.
    fn decide_pointer(&mut self, action: PointerAction, cx: &mut Context<Self>) {
        let crate::Source::Live(_, slot) = &self.source else {
            return;
        };
        let slot = slot.clone();
        self.live.pointer_review = None;
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .ok_or_else(|| anyhow::anyhow!("设备服务未启动"))?
                .pointer(action)
        });
        cx.spawn(async move |weak, cx| {
            if let Err(error) = job.await {
                let _ = weak.update(cx, |this, cx| {
                    this.error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn stop_remote_pointer(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.pointer_session() else {
            return false;
        };
        self.decide_pointer(PointerAction::Stop(session.session), cx);
        true
    }

    pub(super) fn pointer_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ui = current(cx);
        let session = self.pointer_session()?;
        let id = session.session;
        let pending = session.phase == PointerPhase::Pending;
        let review = pending && self.live.pointer_review == Some(id);
        let heading = match session.phase {
            PointerPhase::Pending => "请求控制指针",
            PointerPhase::Allowed => "正在连接",
            PointerPhase::Active => "正在控制指针",
            PointerPhase::Ended => return None,
        };
        let stop = if pending { "拒绝" } else { "停止控制" };
        let action = if pending {
            PointerAction::Decline(id)
        } else {
            PointerAction::Stop(id)
        };
        let peer = column()
            .flex_1()
            .min_w_0()
            .gap(px(3.))
            .child(
                ui.text(format!(
                    "{} · {}",
                    session.peer_name,
                    session.plugin_id.as_str()
                ))
                .truncate(),
            )
            .child(ui.caption(session.peer.to_string()));
        let bar = row()
            .gap(px(12.))
            .child(ui.status(heading, Tone::Warning))
            .child(peer)
            .child(ui.caption("Esc"))
            .child(
                ui.button(format!("pointer-stop-{id}"), stop, ButtonStyle::Quiet)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_page(w, cx);
                        this.decide_pointer(action, cx);
                    })),
            )
            .when(pending && !review, |el| {
                el.child(
                    ui.button(
                        format!("pointer-review-{id}"),
                        "核对请求",
                        ButtonStyle::Primary,
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_page(w, cx);
                        if this
                            .pointer_session()
                            .is_some_and(|p| p.session == id && p.phase == PointerPhase::Pending)
                        {
                            this.live.pointer_review = Some(id);
                            cx.notify();
                        }
                    })),
                )
            });
        let banner = panel(ui)
            .flex_none()
            .px(px(16.))
            .py(px(12.))
            .mb(px(12.))
            .gap(px(8.))
            .child(bar);
        if !review {
            return Some(banner);
        }
        // Keep approval off the review button's hit area. A double click cannot grant control.
        let warning = column()
            .min_w_0()
            .flex_1()
            .gap(px(4.))
            .child(ui.text(format!(
                "允许 {} 移动、点击、滚动和拖拽？",
                session.plugin_id.as_str()
            )))
            .child(
                ui.caption("连接未加密，设备 ID 无法证明身份。请当面核对，仅在可信网络中允许。"),
            );
        let accept = ui
            .button(
                format!("pointer-accept-{id}"),
                "仅允许本次",
                ButtonStyle::Primary,
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.focus_page(w, cx);
                if this.live.pointer_review == Some(id) {
                    this.decide_pointer(PointerAction::Accept(id), cx);
                }
            }));
        Some(banner.child(row().gap(px(12.)).child(warning).child(accept)))
    }
}
