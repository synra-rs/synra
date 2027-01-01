use super::*;

impl DevicePage {
    pub(super) fn subscribe(host: &Host, w: &Window, cx: &mut Context<Self>) -> Task<()> {
        let stream = host.subscribe();
        cx.spawn_in(w, async move |weak, cx| {
            while let Ok(next) = stream.recv().await {
                if weak
                    .update_in(cx, |this, w, cx| this.publish(next, w, cx))
                    .is_err()
                {
                    return;
                }
            }
            let _ = weak.update_in(cx, |this, w, cx| {
                this.state.closed = true;
                this.state.pending = None;
                this.state.review = None;
                this.focus.focus(w, cx);
                this.message("设备服务已停止，请重新打开应用", cx);
            });
        })
    }

    pub(super) fn publish(&mut self, next: Arc<Snapshot>, w: &mut Window, cx: &mut Context<Self>) {
        let previous = self.state.snap.clone();
        let was_reviewing = self.state.review.is_some();
        if !self.state.refresh(next) {
            return;
        }
        let current = &self.state.snap;
        let pair = current.pairing.as_ref();
        let changed = pair.map(Pairing::id) != previous.pairing.as_ref().map(Pairing::id);
        let stale = was_reviewing && self.state.review.is_none();
        if changed && pair.is_some() {
            self.cancel.focus(w, cx);
            if matches!(pair, Some(Pairing::Incoming(_))) && !w.is_window_active() {
                w.request_attention();
            }
        } else if changed || stale {
            self.focus.focus(w, cx);
        }
        if stale && pair.is_none() {
            self.message("设备状态已变化，请重新核对", cx);
        } else if let Some(event) = current.notice
            && (current.notice != previous.notice
                || changed && pair.is_none() && current.paired_count != previous.paired_count
                || event == synra_host::diagnostics::Event::HistoryRemoved
                    && current.seen_devices().count() < previous.seen_devices().count())
        {
            self.message(event.describe().message, cx);
        }
        cx.notify();
    }

    /// Read the reviewed session here. Delayed worker completions cannot mutate later requests.
    pub(super) fn dispatch(&mut self, command: Command, cx: &mut Context<Self>) {
        let Some(request) = self.state.begin(&command) else {
            return;
        };
        let epoch = self.state.snap.epoch;
        let host = self.host.clone();
        let work = cx
            .background_executor()
            .spawn(async move { command.execute(&host, epoch) });
        cx.spawn(async move |weak, cx| {
            let result = work.await;
            let _ = weak.update(cx, |this, cx| {
                if !this.state.finish(epoch, request) {
                    return;
                }
                if let Err(message) = result {
                    this.message(message, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
