use super::*;
use gpui::{FocusHandle, KeyDownEvent, Role};
use std::time::Duration;
use synra_host::{Pairing, RequestId, TransferAction, TransferState};

/// This state belongs to one window. The host owns the queue and each decision.
pub(crate) struct Incoming {
    id: RequestId,
    review: bool,
    prior: Option<gpui::WeakFocusHandle>,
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
            // An incoming prompt can interrupt an IME composition. Escape must
            // never decide that request on the user's behalf.
            "escape" if !event.is_held && matches!(pair, Some(Pairing::Outgoing(_))) => {
                self.host_command(
                    move |host| host.pairing(synra_host::PairingAction::Cancel(id)),
                    cx,
                );
            }
            "escape" if !event.is_held && pair.is_none() => {
                self.host_command(move |host| host.transfer(TransferAction::Later(id)), cx);
            }
            "tab" => {
                let [first, second, third] = &current.buttons;
                let order: &[&FocusHandle] = match pair {
                    Some(Pairing::Outgoing(_)) => &[first],
                    Some(_) => &[first, second, third],
                    None => &[third, first, second],
                };
                synra_ui::overlay::cycle_focus(order, event.keystroke.modifiers.shift, window, cx);
            }
            _ => {}
        }
    }

    fn watch_incoming(&mut self, cx: &mut Context<Self>) {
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
        self.watch_incoming(cx);
        let foreground = window.is_window_active() && window.visibility().is_visible();
        #[cfg(feature = "smoke")]
        let foreground = foreground || self.simulate_prompt_foreground;
        let active = foreground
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
            let owned = previous.as_ref().is_some_and(|dialog| {
                dialog.focus.contains_focused(window, cx) || dialog.focus.is_focused(window)
            });
            let prior = match previous {
                Some(dialog) => dialog.prior,
                None => window.focused(cx).map(|focus| focus.downgrade()),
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
            } else if owned || window.focused(cx).is_none() {
                if let Some(focus) = prior.and_then(|handle| handle.upgrade()) {
                    focus.focus(window, cx);
                } else {
                    self.focus_page(window, cx);
                }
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
            .w(self.layout.modal_width(490.))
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
}
