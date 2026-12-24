use super::*;
use gpui::{FocusHandle, KeyDownEvent, Role};
use std::time::Duration;
use synra_host::{Pairing, RequestId, TransferAction, TransferState};

/// This state belongs to one window. The host owns the queue and each decision.
pub(crate) struct Incoming {
    id: RequestId,
    review: bool,
    prior: Option<FocusHandle>,
    focus: FocusHandle,
    pub(super) buttons: [FocusHandle; 3],
}

impl Workspace {
    fn incoming_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(current) = &self.live.incoming else {
            return;
        };
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        let id = current.id;
        if snapshot.prompt() != Some(id) || self.command_pending() {
            return;
        }
        let pair = snapshot.pairing.as_ref().filter(|p| p.id() == id);
        match event.keystroke.key.as_str() {
            "escape" if !event.is_held && pair.is_none() => {
                self.host_command(move |host| host.transfer(TransferAction::Later(id)), cx);
            }
            "tab" => {
                let order: &[usize] = match pair {
                    Some(Pairing::Outgoing(_)) => &[0],
                    Some(_) => &[0, 1, 2],
                    None => &[2, 0, 1],
                };
                let position = order
                    .iter()
                    .position(|&i| current.buttons[i].is_focused(window));
                let index = if event.keystroke.modifiers.shift {
                    (position.unwrap_or(0) + order.len() - 1) % order.len()
                } else {
                    position.map_or(0, |i| (i + 1) % order.len())
                };
                current.buttons[order[index]].focus(window, cx);
            }
            _ => {}
        }
    }

    fn watch_incoming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.live.inbox.as_ref().is_some_and(|inbox| {
            !inbox.busy() && inbox.cursors.is_empty() && inbox.latest != self.latest_saved()
        }) {
            self.browse_inbox(crate::live::inbox::Browse::First, window, cx);
        }
        let ticking = self.live.snapshot.as_ref().is_some_and(|s| {
            s.transfers.iter().any(|t| {
                t.status.awaiting()
                    || t.finished
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
            })
        });
        if ticking && self.live.tick.is_none() {
            self.live.tick = Some(cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = weak.update(cx, |this, cx| {
                    this.live.tick = None;
                    cx.notify();
                });
            }));
        }
    }

    pub(super) fn incoming_layer(
        &mut self,
        root: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.watch_incoming(window, cx);
        let active = window.is_window_active()
            && window.visibility().is_visible()
            && self.guest.as_ref().is_none_or(|g| g.active && !g.picking)
            && self.plugins.file.is_none()
            && self.plugins.choosing.is_none()
            && self.plugins.confirm.is_none()
            && self.plugins.sync.is_none();
        let next = self
            .live
            .snapshot
            .as_ref()
            .and_then(|s| s.prompt())
            .filter(|_| active);
        let review = self.live.snapshot.as_ref().is_some_and(|s| {
            s.transfers
                .iter()
                .any(|t| Some(t.id) == next && t.status == TransferState::Reviewing)
        });
        if self.live.incoming.as_ref().map(|d| (d.id, d.review)) != next.map(|id| (id, review)) {
            let previous = self.live.incoming.take();
            let prior = match previous {
                Some(dialog) => dialog.prior,
                None => window.focused(cx),
            };
            if let Some(id) = next {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                self.live.incoming = Some(Incoming {
                    id,
                    review,
                    prior,
                    focus,
                    buttons: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                });
            } else if let Some(focus) = prior {
                focus.focus(window, cx);
            } else {
                self.focus_page(window, cx);
            }
        }
        let Some(dialog) = &self.live.incoming else {
            return root;
        };
        let Some(snapshot) = &self.live.snapshot else {
            return root;
        };
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let id = dialog.id;
        let height = f32::from(window.viewport_size().height);
        let modal = panel(ui)
            .p(px(20.))
            .gap(px(12.))
            .w(px(490.))
            .max_w_full()
            .shadow_lg();
        let (name, content) = if let Some(pair) = snapshot.pairing.as_ref().filter(|p| p.id() == id)
        {
            let name = lang.text("设备配对", "Pair device");
            (
                name,
                self.pairing_prompt(modal.h(px((height - 48.).min(550.))), pair, cx),
            )
        } else if let Some(task) = snapshot
            .transfers
            .iter()
            .find(|t| t.id == id && t.status.awaiting())
        {
            let name = if task.review.is_some() {
                lang.text("确认安装插件", "Confirm installation")
            } else if task.is_plugin() {
                lang.text("接收插件包", "Receive plugin")
            } else {
                lang.text("接收文件", "Receive file")
            };
            let scroll = column()
                .id(format!("receive-content-{id}-{review}"))
                .max_h(px((height - 155.).max(160.)))
                .overflow_y_scroll()
                .child(self.transfer_card(task, true, cx));
            (name, modal.child(title(ui, name)).child(scroll))
        } else {
            return root;
        };
        let layer = modal_layer(content)
            .id(format!("incoming-{id}-{review}"))
            .track_focus(&dialog.focus)
            .role(Role::AlertDialog)
            .aria_label(name)
            .on_key_down(cx.listener(Self::incoming_key));
        root.child(layer)
    }

    pub(super) fn transfer_banner(&self, mut root: Div, cx: &mut Context<Self>) -> Div {
        let Some(snapshot) = &self.live.snapshot else {
            return root;
        };
        if self.live.inbox.is_some() {
            return root;
        }
        let ui = current(cx);
        let lang = crate::language::language(cx);
        for task in snapshot
            .transfers
            .iter()
            .filter(|task| {
                matches!(
                    task.status,
                    TransferState::Requesting
                        | TransferState::Receiving
                        | TransferState::Cancelling
                ) || task
                    .finished
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
            })
            .take(3)
        {
            let mut bar = row()
                .flex_none()
                .gap(px(10.))
                .px(px(14.))
                .py(px(6.))
                .mb(px(8.))
                .bg(rgb(ui.raised))
                .rounded(px(10.))
                .child(transfer::badge(ui, task, lang))
                .child(
                    ui.text(task.file_name.to_string())
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                );
            if matches!(
                task.status,
                TransferState::Requesting | TransferState::Receiving
            ) && task.review.is_none()
            {
                if task.status == TransferState::Receiving {
                    bar = bar.child(ui.caption(format!(
                        "{} / {}",
                        transfer::bytes(task.received),
                        transfer::bytes(task.total)
                    )));
                }
                if !self.command_pending() {
                    bar = bar.child(transfer::action(
                        task,
                        lang.text("取消接收", "Cancel transfer"),
                        TransferAction::Cancel(task.id),
                        ButtonStyle::Quiet,
                        cx,
                    ));
                }
            }
            root = root.child(bar);
        }
        root
    }
}
