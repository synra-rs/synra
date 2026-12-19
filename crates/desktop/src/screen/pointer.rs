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
        let lang = crate::language::language(cx);
        let crate::Source::Live(_, slot) = &self.source else {
            return;
        };
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .ok_or_else(|| {
                    anyhow::anyhow!(lang.text("设备服务未启动", "Device service unavailable"))
                })?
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
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let session = self.pointer_session()?;
        let id = session.session;
        let heading = match session.phase {
            PointerPhase::Pending | PointerPhase::Allowed => lang.text("正在连接", "Connecting"),
            PointerPhase::Active => lang.text("正在控制指针", "Controlling pointer"),
            PointerPhase::Ended => return None,
        };
        let stop = lang.text("停止控制", "Stop control");
        let action = PointerAction::Stop(id);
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
            );
        Some(bar)
    }
}
