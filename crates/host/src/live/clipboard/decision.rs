//! Only a local, current review can reach a native writer.
use super::ClipboardReview;
use crate::live::{Event, Host};
use anyhow::{Context, Result, ensure};
use std::sync::Arc;
use synra_core::plugin_events::ClipboardOutcome;
use synra_protocol::RequestId;

impl Host {
    pub fn review_clipboard(&self, id: RequestId) -> Result<ClipboardReview> {
        let running = self.running.lock();
        let state = &running.as_ref().context("宿主已停止")?.state;
        let slot = state.clipboard.slot.lock();
        let request = slot
            .pending
            .as_ref()
            .filter(|p| p.review.prompt.id == id && !p.approval.remaining().is_zero())
            .context("请求已失效")?;
        Ok(ClipboardReview {
            prompt: request.review.prompt.clone(),
            text: request.review.text.clone(),
        })
    }

    pub fn decline_clipboard(&self, id: RequestId) -> Result<()> {
        self.resolve_clipboard(id, None)
    }

    /// Consume the exact review before entering the native adapter. Never retry a write.
    pub fn approve_clipboard(&self, review: ClipboardReview) -> Result<()> {
        self.resolve_clipboard(review.prompt.id, Some(review))
    }

    fn resolve_clipboard(&self, id: RequestId, review: Option<ClipboardReview>) -> Result<()> {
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
            let mut slot = state.clipboard.slot.lock();
            ensure!(
                slot.pending
                    .as_ref()
                    .is_some_and(|p| p.review.prompt.id == id
                        && review.as_ref().is_none_or(|r| {
                            r.prompt == p.review.prompt && Arc::ptr_eq(&r.text, &p.review.text)
                        })),
                "请求已失效"
            );
            slot.pending.take().context("请求已失效")?
        };
        let _ = state.dirty.try_send(());
        let writer = state
            .clipboard
            .writer
            .lock()
            .clone()
            .context("剪贴板不可用")?;
        let status = incoming
            .approval
            .resolve(approve, || writer(&incoming.review.text))?;
        if matches!(status, ClipboardOutcome::Written) {
            state.report(Event::ClipboardWritten);
        }
        ensure!(
            matches!(
                status,
                ClipboardOutcome::Written | ClipboardOutcome::Declined
            ),
            "剪贴板未写入"
        );
        Ok(())
    }

    #[cfg(any(test, feature = "test-peer"))]
    pub fn record_clipboard(&self, writer: super::Writer) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("host stopped")?.state;
        ensure!(
            state.simulation.is_some(),
            "requires an isolated loopback profile"
        );
        *state.clipboard.writer.lock() = Some(writer);
        Ok(())
    }
}
