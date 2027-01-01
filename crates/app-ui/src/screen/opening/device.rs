//! External input can point to a device, but only a user action may scan or navigate.
use super::*;

#[cfg(all(test, feature = "smoke"))]
mod tests;
use crate::model::search::Target as Destination;
use synra_host::{DeviceId, Language, Snapshot, diagnostics::Event};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Wait,
    Local,
    Retry,
    Scan,
    Scanning,
    View,
}

impl Action {
    fn for_snapshot(snapshot: &Snapshot, id: DeviceId) -> Self {
        if snapshot.pairing.is_some()
            || snapshot.approval.is_some()
            || snapshot.plugins.review.is_some()
            || snapshot
                .pointer
                .as_ref()
                .is_some_and(|p| p.phase != synra_host::PointerPhase::Ended)
            || snapshot
                .transfers
                .iter()
                .any(|row| row.status == synra_host::TransferState::Pending)
        {
            Self::Wait
        } else if snapshot.local_id == id {
            Self::Local
        } else if snapshot.devices_unavailable() {
            Self::Retry
        } else if snapshot.devices.iter().any(|d| d.device_id == id) {
            Self::View
        } else if snapshot.scan.is_some() {
            Self::Scanning
        } else {
            Self::Scan
        }
    }

    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Wait => lang.text("等待处理", "Waiting"),
            Self::Local => lang.text("本机设备", "This device"),
            Self::Retry => lang.text("重试读取", "Retry"),
            Self::Scan => lang.text("扫描查找", "Scan"),
            Self::Scanning => lang.text("扫描中…", "Scanning…"),
            Self::View => lang.text("查看设备", "View device"),
        }
    }

    fn enabled(self) -> bool {
        matches!(self, Self::Retry | Self::Scan | Self::View)
    }
}

impl Workspace {
    pub(in crate::screen) fn copy_link_button(
        &self,
        device: DeviceId,
        cx: &mut Context<Self>,
    ) -> synra_ui::Button {
        let lang = crate::language::language(cx);
        let label = if self.copied == Some(device) {
            lang.text("已复制设备链接", "Device link copied")
        } else {
            lang.text("复制本机设备链接", "Copy device link")
        };
        current(cx)
            .button("copy-device-link", label, ButtonStyle::Quiet)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.page == Page::Settings
                    && this
                        .live
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.local_id == device)
                {
                    let link = crate::opening::device_link(device);
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
                    this.copied = Some(device);
                    cx.notify();
                }
            }))
    }

    fn link_action(&self, device: DeviceId) -> Action {
        let Some(snapshot) = &self.live.snapshot else {
            return Action::Wait;
        };
        if !self.can_search()
            || self.command_pending()
            || self.plugins.busy()
            || self.palette.is_some()
            || self.settings.editor.is_some()
            || self.settings.source_edit().is_some()
            || self.stopping()
        {
            return Action::Wait;
        }
        Action::for_snapshot(snapshot, device)
    }

    fn handle_device_link(
        &mut self,
        request: RequestId,
        expected: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(Open {
            id,
            target: Target::Device(device),
            ..
        }) = slot.opens.peek()
        else {
            return;
        };
        if request != id || !expected.enabled() || self.link_action(device) != expected {
            return;
        }
        let Some(host) = slot.get() else { return };
        let latest = host.snapshot();
        if self
            .live
            .snapshot
            .as_ref()
            .is_none_or(|s| s.epoch != latest.epoch)
            || Action::for_snapshot(&latest, device) != expected
        {
            return;
        }
        match expected {
            Action::Retry => self.host_command(synra_host::Host::retry_devices, cx),
            Action::Scan => self.scan_devices(cx),
            Action::View if slot.opens.take(request).is_some() => {
                self.refresh_open(cx);
                self.follow_target(Destination::Device(device), window, cx);
            }
            _ => {}
        }
    }

    pub(super) fn device_banner(
        &self,
        request: RequestId,
        device: DeviceId,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let action = self.link_action(device);
        let title = match (action, self.live.snapshot.as_ref().and_then(|s| s.notice)) {
            (Action::Scan, Some(Event::ScanFailed)) => lang.text(
                "上次广播未发出，请检查网络",
                "Last broadcast failed. Check the network.",
            ),
            (Action::Scan, Some(Event::ScanFinished)) => {
                lang.text("列表中暂无该设备", "Device not listed")
            }
            (Action::Scan, _) => lang.text("尚未发现链接中的设备", "Device not found yet"),
            (Action::Retry, _) => lang.text("读取设备失败", "Device list unavailable"),
            _ => lang.text("外部设备链接", "External device link"),
        };
        let style = if action.enabled() {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Disabled
        };
        let button = ui
            .button(
                format!("device-link-{request}-{action:?}"),
                action.label(lang),
                style,
            )
            .when(action.enabled(), |button| {
                button.on_click(cx.listener(move |this, _, w, cx| {
                    this.handle_device_link(request, action, w, cx);
                }))
            });
        row()
            .py(px(8.))
            .gap(px(10.))
            .flex_wrap()
            .child(
                column()
                    .gap(px(3.))
                    .child(
                        ui.text(title)
                            .id("link-status")
                            .role(gpui::Role::Status)
                            .aria_label(title),
                    )
                    .child(ui.caption(device.to_string())),
            )
            .child(div().flex_1())
            .child(
                ui.button(
                    format!("dismiss-device-{request}"),
                    lang.text("忽略", "Dismiss"),
                    ButtonStyle::Quiet,
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.resolve_open(request, false, w, cx);
                })),
            )
            .child(button)
    }
}
