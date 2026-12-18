//! Only a local, current review can reach a native adapter.
use super::{ActionReview, ReviewAction};
use crate::live::{Event, Host};
use anyhow::{Context, Result, ensure};
use std::sync::Arc;
use synra_core::plugin_events::ActionOutcome;
use synra_protocol::RequestId;

impl Host {
    pub fn review_action(&self, id: RequestId) -> Result<ActionReview> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        let slot = state.approval.slot.lock();
        let request = slot
            .pending
            .as_ref()
            .filter(|p| p.review.prompt.id == id && !p.approval.remaining().is_zero())
            .context("请求已失效")?;
        Ok(ActionReview {
            prompt: request.review.prompt.clone(),
            text: request.review.text.clone(),
            origin: request.review.origin.clone(),
        })
    }

    pub fn decline_action(&self, id: RequestId) -> Result<()> {
        self.resolve_action(id, None)
    }

    /// Consume the exact review before entering the native adapter. Never retry a side effect.
    pub fn approve_action(&self, review: ActionReview) -> Result<()> {
        self.resolve_action(review.prompt.id, Some(review))
    }

    fn resolve_action(&self, id: RequestId, review: Option<ActionReview>) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        let approve = review.is_some();
        ensure!(
            !approve
                || state
                    .pointer_snapshot()
                    .is_none_or(|p| p.phase == crate::PointerPhase::Ended),
            "请先结束远程指针会话"
        );
        let incoming = {
            let mut slot = state.approval.slot.lock();
            ensure!(
                slot.pending
                    .as_ref()
                    .is_some_and(|p| p.review.prompt.id == id
                        && review.as_ref().is_none_or(|r| {
                            r.prompt == p.review.prompt
                                && r.origin == p.review.origin
                                && Arc::ptr_eq(&r.text, &p.review.text)
                        })),
                "请求已失效"
            );
            slot.pending.take().context("请求已失效")?
        };
        let _ = state.dirty.try_send(());
        let action = incoming.review.prompt.action;
        let handler = state
            .approval
            .handlers
            .lock()
            .get(action)
            .cloned()
            .context("操作不可用")?;
        let state = Arc::clone(state);
        let status = incoming.approval.resolve(approve, |bound| {
            // Do not hold the command lock across a potentially slow OS handoff.
            drop(running);
            bound == action && handler(&incoming.review.text)
        })?;
        if matches!(status, ActionOutcome::Completed) {
            state.report(match action {
                ReviewAction::WriteClipboard => Event::ClipboardWritten,
                ReviewAction::OpenUrl => Event::UrlDispatched,
            });
        }
        ensure!(
            matches!(status, ActionOutcome::Completed | ActionOutcome::Declined),
            "操作未完成"
        );
        Ok(())
    }

    #[cfg(any(test, feature = "test-peer"))]
    pub fn record_action(&self, action: ReviewAction, handler: super::Handler) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("host stopped")?.state;
        ensure!(
            state.simulation.is_some(),
            "requires an isolated loopback profile"
        );
        state.approval.handlers.lock().record(action, handler);
        Ok(())
    }
}
