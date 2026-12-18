//! File completion notifications are independent from the wake path for
//! incoming requests. At most one generic shell message may be in flight.
use gpui::{Context, Task};
use synra_host::Snapshot;

use super::{Source, Workspace};

#[derive(Default)]
pub(crate) struct Receipts {
    saving: Option<Task<()>>,
    sending: Option<Task<()>>,
    pub save_failed: bool,
    pub send_failed: bool,
    #[cfg(feature = "smoke")]
    pub submitted: usize,
}

impl Receipts {
    pub fn sending(&self) -> bool {
        self.sending.is_some()
    }

    pub fn saving(&self) -> bool {
        self.saving.is_some()
    }
}

impl Workspace {
    pub(crate) fn set_receipt_alerts(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let receipts = &mut self.system.receipts;
        if !self.settings.system || receipts.saving() {
            return;
        }
        let slot = slot.clone();
        receipts.save_failed = false;
        let work = cx.background_executor().spawn(async move {
            slot.get()
                .is_some_and(|host| host.set_notify_on_receive(enabled).is_ok())
        });
        receipts.saving = Some(cx.spawn(async move |weak, cx| {
            let saved = work.await;
            let _ = weak.update(cx, |this, cx| {
                let state = &mut this.system.receipts;
                state.saving = None;
                state.save_failed = !saved;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn follow_receipts(&mut self, next: &Snapshot, cx: &mut Context<Self>) {
        let Some(previous) = self.live.snapshot.as_deref() else {
            return;
        };
        let receipts = &mut self.system.receipts;
        if !next.notify_on_receive() {
            receipts.send_failed = false;
        }
        if !next.has_new_receipt_since(previous) || receipts.sending() {
            return;
        }
        let Some(icon) = self.controls.as_ref().and_then(|c| c.receipt_target()) else {
            return;
        };
        let language = crate::language::language(cx);
        let worker = cx
            .background_executor()
            .spawn(async move { crate::resident::receipts::submit(icon, language) });
        receipts.sending = Some(cx.spawn(async move |weak, cx| {
            let sent = worker.await;
            let _ = weak.update(cx, |this, cx| {
                let state = &mut this.system.receipts;
                state.sending = None;
                state.send_failed = !sent;
                #[cfg(feature = "smoke")]
                if sent {
                    state.submitted += 1;
                }
                cx.notify();
            });
        }));
    }
}
