//! A decision belongs to exactly the device or history reviewed in one dialog.
use super::{Page, Workspace};
use gpui::{Context, FocusHandle, KeyDownEvent, Window};
pub(crate) use synra_host::DeviceChange as Change;
use synra_host::{DeviceId, PointerPhase, RequestId, Snapshot, directory::SeenHistory};

pub(crate) struct Decision {
    pub token: RequestId,
    epoch: RequestId,
    pub target: Target,
}

pub(crate) enum Target {
    Device {
        id: DeviceId,
        name: String,
        change: Change,
    },
    History(SeenHistory),
}

impl Decision {
    pub fn change(&self) -> Option<Change> {
        match self.target {
            Target::Device { change, .. } => Some(change),
            Target::History(_) => None,
        }
    }

    fn device_id(&self) -> Option<DeviceId> {
        match self.target {
            Target::Device { id, .. } => Some(id),
            Target::History(_) => None,
        }
    }

    fn matches(&self, snapshot: &Snapshot) -> bool {
        snapshot.epoch == self.epoch
            && !snapshot.devices_unavailable()
            && snapshot.pairing.is_none()
            && snapshot
                .pointer
                .as_ref()
                .is_none_or(|p| p.phase == PointerPhase::Ended)
            && match &self.target {
                Target::History(history) => history.matches(snapshot),
                Target::Device { id, name, change } => snapshot.devices.iter().any(|d| {
                    d.device_id == *id
                        && d.display_name == *name
                        && snapshot.device_group(d).change() == Some(*change)
                }),
            }
    }
}

pub(crate) struct DeviceDialog {
    pub invalidated: bool,
    pub decision: Decision,
    pub cancel: FocusHandle,
    pub apply: FocusHandle,
}

impl Workspace {
    pub(crate) fn review_history_row(
        &mut self,
        id: DeviceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.devices.index_of(id) {
            self.review_at(index, Change::RemoveHistory, window, cx);
        }
    }

    pub(crate) fn review_device(
        &mut self,
        id: DeviceId,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.devices.position()
            && self.devices.is_selected(id)
        {
            self.review_at(index, change, window, cx);
        }
    }

    fn review_at(
        &mut self,
        index: usize,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(device) = self.devices.at(index) else {
            return;
        };
        let target = Target::Device {
            id: device.device_id,
            change,
            name: device.display_name.clone(),
        };
        self.review_target(target, window, cx);
    }

    pub(crate) fn review_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(history) = self.live.snapshot.as_deref().and_then(SeenHistory::capture) {
            self.review_target(Target::History(history), window, cx);
        }
    }

    fn review_target(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        if self.page != Page::Devices
            || self.command_pending()
            || self.live.confirm.is_some()
            || self.palette.is_some()
        {
            return;
        }
        let decision = Decision {
            token: RequestId::new(),
            epoch: snapshot.epoch,
            target,
        };
        if !decision.matches(snapshot) {
            return;
        }
        if let Some(id) = decision.device_id()
            && !self.devices.is_selected(id)
        {
            self.devices.select(id);
            self.copied = None;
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
            && decision
                .device_id()
                .is_none_or(|id| self.devices.is_selected(id))
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| decision.matches(s))
    }

    fn focus_devices(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Devices && self.layout.compact && self.showing_device() {
            self.copy_focus.focus(window, cx);
        } else if self.page == Page::Devices && !self.devices.is_empty() {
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
        let lost_action =
            self.device_action_focus.is_focused(window) && self.live.snapshot.is_none();
        if lost_action
            || (self.list_focus.is_focused(window) && self.devices.is_empty())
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
        let Some(dialog) = self
            .live
            .confirm
            .take_if(|dialog| dialog.decision.token == token)
        else {
            return;
        };
        let valid = self.current_decision(&dialog);
        let decision = dialog.decision;
        self.focus_devices(window, cx);
        cx.notify();
        if !apply || !valid {
            return;
        }
        let lang = crate::language::language(cx);
        let id = decision.device_id();
        let action = move |host: &synra_host::Host| {
            anyhow::ensure!(
                decision.matches(&host.snapshot()),
                "{}",
                lang.text(
                    "设备关系已变化，请重新选择。",
                    "Device changed. Please select it again."
                )
            );
            match decision.target {
                Target::History(history) => host.clear_seen_history(&history),
                Target::Device { id, name, change } => host.remove_relationship(id, &name, change),
            }
        };
        match id {
            Some(id) => self.device_command(id, action, cx),
            None => self.host_command(action, cx),
        }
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
            "escape" if !event.is_held => {
                self.decide_device(dialog.decision.token, false, window, cx)
            }
            "tab" => synra_ui::overlay::cycle_focus(
                &[&dialog.cancel, &dialog.apply],
                event.keystroke.modifiers.shift,
                window,
                cx,
            ),
            _ => (),
        }
        cx.stop_propagation();
    }
}
