//! A decision belongs to the device and relationship shown in one dialog.
use super::{Page, Workspace};
use gpui::{Context, FocusHandle, KeyDownEvent, Window};
use synra_host::{DeviceCard, DeviceId, PairingAction, PointerPhase, RequestId, Snapshot};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Forget,
    Unblock,
}

impl Change {
    pub fn for_card(card: &DeviceCard) -> Option<Self> {
        if card.blocked {
            Some(Self::Unblock)
        } else if card.paired {
            Some(Self::Forget)
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub(crate) struct Decision {
    pub token: RequestId,
    epoch: RequestId,
    pub id: DeviceId,
    pub name: String,
    pub change: Change,
}

impl Decision {
    fn matches(&self, snapshot: &Snapshot) -> bool {
        snapshot.epoch == self.epoch
            && snapshot.pairing.is_none()
            && snapshot
                .pointer
                .as_ref()
                .is_none_or(|p| p.phase == PointerPhase::Ended)
            && snapshot.devices.iter().any(|d| {
                d.device_id == self.id
                    && d.display_name == self.name
                    && Change::for_card(d) == Some(self.change)
            })
    }
}

pub(crate) struct DeviceDialog {
    pub invalidated: bool,
    pub decision: Decision,
    pub cancel: FocusHandle,
    pub apply: FocusHandle,
}

impl Workspace {
    pub(crate) fn review_device(
        &mut self,
        id: DeviceId,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(snapshot), Some(device)) = (&self.live.snapshot, self.devices.current()) else {
            return;
        };
        if self.page != Page::Devices
            || device.device_id != id
            || self.command_pending()
            || self.live.confirm.is_some()
            || self.palette.is_some()
        {
            return;
        }
        let decision = Decision {
            token: RequestId::new(),
            epoch: snapshot.epoch,
            id,
            change,
            name: device.display_name.clone(),
        };
        if !decision.matches(snapshot) {
            return;
        }
        let cancel = cx.focus_handle().tab_stop(true);
        cancel.focus(window, cx);
        self.live.confirm = Some(DeviceDialog {
            invalidated: false,
            decision,
            cancel,
            apply: cx.focus_handle().tab_stop(true),
        });
        cx.notify();
    }

    fn current_decision(&self, dialog: &DeviceDialog) -> bool {
        let decision = &dialog.decision;
        !dialog.invalidated
            && self.page == Page::Devices
            && self.devices.is_selected(decision.id)
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| decision.matches(s))
    }

    fn focus_devices(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Devices && self.devices.len() > 0 {
            self.list_focus.focus(window, cx);
        } else {
            self.focus_page(window, cx);
        }
    }

    pub(crate) fn follow_device_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.live.confirm {
            if self.current_decision(dialog) {
                return;
            }
            let owned = dialog.cancel.is_focused(window) || dialog.apply.is_focused(window);
            self.live.confirm = None;
            if owned {
                self.focus_devices(window, cx);
            }
        }
        if self.page != Page::Devices {
            return;
        }
        let pending = self
            .live
            .snapshot
            .as_ref()
            .is_some_and(|s| s.pairing.is_some());
        let lost_action = self.device_action_focus.is_focused(window)
            && self.devices.current().is_some_and(|d| {
                Change::for_card(d).is_none()
                    && !self
                        .live
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.nearby.contains(&d.device_id))
            });
        if lost_action
            || (self.list_focus.is_focused(window) && self.devices.len() == 0)
            || ((self.device_action_focus.is_focused(window) || self.copy_focus.is_focused(window))
                && (pending || self.devices.current().is_none()))
        {
            self.focus_devices(window, cx);
        }
    }

    pub(crate) fn decide_device(
        &mut self,
        token: RequestId,
        apply: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.live.confirm.as_ref() else {
            return;
        };
        if dialog.decision.token != token {
            return;
        }
        let valid = self.current_decision(dialog);
        let decision = dialog.decision.clone();
        self.live.confirm = None;
        self.focus_devices(window, cx);
        cx.notify();
        if !apply || !valid {
            return;
        }
        let lang = crate::language::language(cx);
        self.device_command(
            decision.id,
            move |host| {
                anyhow::ensure!(
                    decision.matches(&host.snapshot()),
                    "{}",
                    lang.text(
                        "设备关系已变化，请重新选择。",
                        "Device changed. Please select it again."
                    )
                );
                host.pairing(match decision.change {
                    Change::Forget => PairingAction::Forget(decision.id),
                    Change::Unblock => PairingAction::Unblock(decision.id),
                })
            },
            cx,
        );
    }

    pub(super) fn device_dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &self.live.confirm else {
            return;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.decide_device(dialog.decision.token, false, window, cx),
            "tab" if dialog.cancel.is_focused(window) => dialog.apply.focus(window, cx),
            "tab" => dialog.cancel.focus(window, cx),
            _ => (),
        }
        cx.stop_propagation();
    }
}
