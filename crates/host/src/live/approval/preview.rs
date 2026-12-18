//! Preview belongs to the local operator. Reserve the slot across provider
//! calls without holding the service, command, or approval locks.
use super::{ActionReview, Effect, Host, content};
use anyhow::{Context, Result, ensure};
use std::sync::Arc;
use synra_protocol::RequestId;

impl Host {
    pub fn review_action(&self, id: RequestId) -> Result<ActionReview> {
        let (state, mut request) = {
            let running = self.running.lock();
            let state = &running.as_ref().context("宿主已停止")?.state;
            ensure!(
                state
                    .pointer_snapshot()
                    .is_none_or(|p| p.phase == crate::PointerPhase::Ended),
                "请先结束远程指针会话"
            );
            let mut slot = state.approval.slot.lock();
            let current = slot
                .pending
                .as_ref()
                .filter(|p| p.review.prompt.id == id && !p.approval.remaining().is_zero())
                .context("请求已失效")?;
            if !matches!(current.effect, Effect::Preview(_)) {
                return Ok(current.review.clone());
            }
            let request = slot.pending.take().context("请求已失效")?;
            slot.reading = Some(request.review.prompt.clone());
            (Arc::clone(state), request)
        };

        let Effect::Preview(read) = std::mem::replace(&mut request.effect, Effect::Share) else {
            unreachable!("only a preview can reserve the slot");
        };
        let authority = request.approval.check_selection();
        let preview = if authority.is_ok() {
            read().and_then(|text| selected_text(&text))
        } else {
            None
        };
        let valid = authority
            .and_then(|()| request.approval.check_selection())
            .is_ok()
            && !state.stop.is_cancelled()
            && state
                .pointer_snapshot()
                .is_none_or(|p| p.phase == crate::PointerPhase::Ended);
        let mut slot = state.approval.slot.lock();
        let current = slot.reading.take_if(|prompt| prompt.id == id).is_some();
        if let Some(text) = preview
            && current
            && valid
        {
            request.review.text = text;
            let review = request.review.clone();
            slot.pending = Some(request);
            drop(slot);
            let _ = state.dirty.try_send(());
            return Ok(review);
        }
        drop(slot);
        let _ = state.dirty.try_send(());
        if current && valid {
            state.report(crate::live::Event::SelectionUnavailable);
        }
        let _ = request.approval.resolve(current && valid, |_| false);
        anyhow::bail!("选区不可用或请求已失效")
    }

    #[cfg(any(test, feature = "test-peer"))]
    pub fn record_selection(
        &self,
        read: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    ) -> Result<()> {
        let running = self.running.lock();
        let state = &running.as_ref().context("host stopped")?.state;
        ensure!(
            state.simulation.is_some(),
            "requires an isolated loopback profile"
        );
        state.approval.handlers.lock().selection = Some(super::native::Adapter::Sample(read));
        Ok(())
    }
}

fn selected_text(text: &str) -> Option<Arc<str>> {
    (content::single_line(text, 1024) && text.chars().count() <= 500).then(|| text.into())
}

#[test]
fn reject_hidden_or_truncated_selection() {
    assert_eq!(selected_text("Hello 世界").as_deref(), Some("Hello 世界"));
    for text in [
        "",
        " password",
        "one\ntwo",
        "hidden\u{202e}",
        "line\tend",
        &"a".repeat(501),
        &"文".repeat(342),
    ] {
        assert!(selected_text(text).is_none());
    }
}
