//! Keep plaintext out of shared snapshots, navigation history and error feedback.
use super::*;
mod countdown;
use crate::workspace::Page;
use countdown::Countdown;
use gpui::{AppContext, Entity};
use synra_host::{ActionReview, PointerPhase, RequestId};

#[derive(Default)]
pub(crate) struct Review {
    pub text: Option<ActionReview>,
    clock: Option<(RequestId, Entity<Countdown>)>,
    loading: Option<(RequestId, Task<()>)>,
}

impl Review {
    pub(crate) fn clear(&mut self) -> bool {
        let busy = self.loading.take().is_some();
        self.text.take().is_some() || busy
    }

    pub(crate) fn busy(&self) -> bool {
        self.loading.is_some()
    }

    fn current(snapshot: &Snapshot, id: RequestId) -> bool {
        snapshot.pairing.is_none()
            && snapshot
                .pointer
                .as_ref()
                .is_none_or(|session| session.phase == PointerPhase::Ended)
            && snapshot
                .approval
                .as_ref()
                .is_some_and(|p| p.id == id && p.expires > std::time::Instant::now())
    }

    pub(crate) fn countdown(&self, id: RequestId) -> Option<Entity<Countdown>> {
        self.clock
            .as_ref()
            .filter(|(current, _)| *current == id)
            .map(|(_, entity)| entity.clone())
    }

    pub(super) fn reconcile(&mut self, snapshot: &Snapshot, cx: &mut Context<Workspace>) {
        match &snapshot.approval {
            None => self.clock = None,
            Some(prompt) if self.clock.as_ref().is_none_or(|(id, _)| *id != prompt.id) => {
                self.clock = Some((prompt.id, cx.new(|_| Countdown::new(prompt.expires))));
            }
            _ => {}
        }
        if self
            .loading
            .as_ref()
            .is_some_and(|(id, _)| !Self::current(snapshot, *id))
            || self.text.as_ref().is_some_and(|review| {
                !Self::current(snapshot, review.prompt.id)
                    || snapshot.approval.as_ref() != Some(&review.prompt)
            })
        {
            self.clear();
        }
    }
}

impl Workspace {
    fn approval_ready(&self, id: RequestId) -> bool {
        self.page == Page::Home
            && self.palette.is_none()
            && !self.live.hidden
            && !self.command_pending()
            && self
                .live
                .snapshot
                .as_deref()
                .is_some_and(|s| Review::current(s, id))
    }

    pub(crate) fn open_approval(&mut self, id: RequestId, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if !self.approval_ready(id)
            || self.live.approval.busy()
            || self.live.approval.text.is_some()
        {
            return;
        }
        let slot = slot.clone();
        let read = cx
            .background_executor()
            .spawn(async move { slot.get()?.review_action(id).ok() });
        let task = cx.spawn(async move |weak, cx| {
            let review = read.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.approval.loading = None;
                if this.approval_ready(id) {
                    this.live.approval.text = review;
                }
                cx.notify();
            });
        });
        self.live.approval.loading = Some((id, task));
        cx.notify();
    }

    pub(crate) fn accept_approval(&mut self, id: RequestId, cx: &mut Context<Self>) {
        if !self.approval_ready(id) {
            return;
        }
        if self
            .live
            .approval
            .text
            .as_ref()
            .is_none_or(|r| r.prompt.id != id)
        {
            return;
        }
        let Some(review) = self.live.approval.text.take() else {
            return;
        };
        let lang = crate::language::language(cx);
        let message = if review.prompt.action == synra_host::ReviewAction::SimulateKeys {
            lang.text(
                "按键发送未确认，请核实原窗口和焦点，避免重复操作。",
                "Shortcut delivery unconfirmed. Check the original window and focus before trying again.",
            )
        } else {
            lang.text(
                "操作未完成，请检查权限或请求是否已过期。",
                "Action failed. Check permissions and request expiry.",
            )
        };
        self.host_command(
            move |host| {
                host.approve_action(review)
                    .map_err(|_| anyhow::anyhow!("{message}"))
            },
            cx,
        );
    }
}
