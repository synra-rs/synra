//! Keep plaintext out of shared snapshots, navigation history and error feedback.
use super::*;
use crate::workspace::Page;
use synra_host::{ClipboardReview, PointerPhase, RequestId};

#[derive(Default)]
pub(crate) struct Review {
    pub text: Option<ClipboardReview>,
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
            && snapshot.clipboard.as_ref().is_some_and(|p| p.id == id)
    }

    pub(super) fn reconcile(&mut self, snapshot: &Snapshot) {
        if self
            .loading
            .as_ref()
            .is_some_and(|(id, _)| !Self::current(snapshot, *id))
            || self.text.as_ref().is_some_and(|review| {
                !Self::current(snapshot, review.prompt.id)
                    || snapshot.clipboard.as_ref() != Some(&review.prompt)
            })
        {
            self.clear();
        }
    }
}

impl Workspace {
    fn clipboard_ready(&self, id: RequestId) -> bool {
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

    pub(crate) fn open_clipboard(&mut self, id: RequestId, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        if !self.clipboard_ready(id)
            || self.live.clipboard.busy()
            || self.live.clipboard.text.is_some()
        {
            return;
        }
        let slot = slot.clone();
        let read = cx
            .background_executor()
            .spawn(async move { slot.get()?.review_clipboard(id).ok() });
        let task = cx.spawn(async move |weak, cx| {
            let review = read.await;
            let _ = weak.update(cx, |this, cx| {
                this.live.clipboard.loading = None;
                if this.clipboard_ready(id) {
                    this.live.clipboard.text = review;
                }
                cx.notify();
            });
        });
        self.live.clipboard.loading = Some((id, task));
        cx.notify();
    }

    pub(crate) fn accept_clipboard(&mut self, id: RequestId, cx: &mut Context<Self>) {
        if !self.clipboard_ready(id) {
            return;
        }
        if self
            .live
            .clipboard
            .text
            .as_ref()
            .is_none_or(|r| r.prompt.id != id)
        {
            return;
        }
        let Some(review) = self.live.clipboard.text.take() else {
            return;
        };
        let message = crate::language::language(cx).text(
            "未能写入剪贴板，请检查权限或请求是否已过期。",
            "Could not write to the clipboard. Check permissions and request expiry.",
        );
        self.host_command(
            move |host| {
                host.approve_clipboard(review)
                    .map_err(|_| anyhow::anyhow!("{message}"))
            },
            cx,
        );
    }
}
