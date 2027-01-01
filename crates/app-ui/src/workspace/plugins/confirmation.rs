//! A rendered approval button and its timeout belong to exactly one decision.
use std::time::Duration;

use gpui::{Context, Task};
use synra_host::RequestId;

use super::Workspace;

pub(crate) struct Confirmation<T> {
    pub id: RequestId,
    pub value: T,
    pub scroll: gpui::ScrollHandle,
    _expiry: Task<()>,
}

impl<T> Confirmation<T> {
    pub(super) fn new(
        value: T,
        remaining: Duration,
        cx: &mut Context<Workspace>,
        expire: impl FnOnce(&mut Workspace, RequestId, &mut Context<Workspace>) + 'static,
    ) -> Self {
        let id = RequestId::new();
        let timeout = cx.background_executor().timer(remaining);
        let expiry = cx.spawn(async move |weak, cx| {
            timeout.await;
            let _ = weak.update(cx, |this, cx| expire(this, id, cx));
        });
        Self {
            id,
            value,
            scroll: gpui::ScrollHandle::new(),
            _expiry: expiry,
        }
    }

    /// A stale action must leave both the new value and its timer untouched.
    pub(super) fn claim(slot: &mut Option<Self>, id: RequestId) -> Option<T> {
        slot.take_if(|current| current.id == id).map(|c| c.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_an_identical_review_never_accepts_an_old_decision() {
        let review = || Confirmation {
            id: RequestId::new(),
            value: "same destination",
            scroll: gpui::ScrollHandle::new(),
            _expiry: Task::ready(()),
        };
        let mut slot = Some(review());
        let old = slot.as_ref().unwrap().id;
        assert_eq!(
            Confirmation::claim(&mut slot, old),
            Some("same destination")
        );
        let next = review();
        let current = next.id;
        slot = Some(next);
        assert!(Confirmation::claim(&mut slot, old).is_none());
        assert_eq!(
            Confirmation::claim(&mut slot, current),
            Some("same destination")
        );
        assert!(Confirmation::claim(&mut slot, current).is_none());
    }
}
