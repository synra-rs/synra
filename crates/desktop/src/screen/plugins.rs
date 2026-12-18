//! Trusted package management, separate from any guest-rendered view.
mod audit;
mod decisions;
pub(super) use decisions::{cancel, publisher_message};
mod detail;
mod discovery;
mod file;
mod installed;
mod permissions;
mod surface;
mod sync;
mod window;

use gpui::Stateful;
use synra_host::{PackageReview, PluginAction as Act, PluginCard, PluginLibrary};

use super::*;

fn ability(lang: synra_host::Language, ui: &Palette, cap: &synra_host::Capability) -> Div {
    use synra_host::CapabilityKind::*;
    let description = match cap.kind {
        ReadLocal => lang.text("读取此插件的本地数据", "Read this plugin’s local data"),
        WriteLocal => lang.text(
            "写入和删除此插件的本地数据",
            "Write and delete this plugin’s local data",
        ),
        LocalStorage => lang.text(
            "读写此插件的本地数据",
            "Read and write this plugin’s local data",
        ),
        Devices => lang.text(
            "查看未屏蔽的已配对设备",
            "View paired devices that are not blocked",
        ),
        Send => lang.text(
            "与指定范围内的已配对设备通讯",
            "Communicate with paired devices in the approved scope",
        ),
        Input => lang.text(
            "在手机前台请求远端输入，需要两端确认",
            "Request remote input from a foreground phone app. Both devices must confirm.",
        ),
        ReadSelection => lang.text(
            "允许请求预览原窗口选区。你逐次确认后，插件能读取并发送该段文字。连接未加密。",
            "Allow selection requests. Once approved, the plugin can read and send the previewed text over an unencrypted connection.",
        ),
        SimulateKeys => lang.text(
            "允许请求固定快捷键。每次都需核对原窗口和按键，确认后会切回该窗口。",
            "Review each preset shortcut and its original window before switching back and sending.",
        ),
        OpenApplication => lang.text(
            "共享允许列表中的应用名称和编号，启动前需要本机确认。可在设置中管理列表。",
            "Share registered app names and IDs. Launches require your approval. Manage the list in Settings.",
        ),
        OpenUrl => lang.text(
            "允许已配对设备请求打开 HTTPS 链接，每次都需你查看网址并确认",
            "Let paired devices request an HTTPS link. Review each address before opening.",
        ),
        WriteClipboard => lang.text(
            "允许已配对设备请求写入本机剪贴板，每次都需你查看内容并确认",
            "Let paired devices request a clipboard write. Review and approve each text first.",
        ),
        ControlPointer => lang.text(
            "接收远端指针操作，每次连接仍需你在本机同意",
            "Receive pointer input with your approval for each connection",
        ),
        SendFile => lang.text(
            "发送你为指定设备选择的文件，或取消本插件的发送",
            "Send files you select for a device or cancel this plugin’s transfers",
        ),
        ReadTransfer => lang.text(
            "读取本插件的发送进度和结果",
            "Read progress and results of this plugin’s transfers",
        ),
        Emit => lang.text(
            "在本机发布此插件声明的事件",
            "Publish events declared by this plugin on this device",
        ),
        Subscribe => lang.text(
            "接收本机及已配对设备发来的匹配事件",
            "Receive matching events from this device and paired devices",
        ),
        WatchDevices => lang.text(
            "接收已配对设备的变化提醒，需要设备列表权限",
            "Watch paired devices. Requires device list access.",
        ),
        Log => lang.text("记录插件日志元数据", "Record plugin log metadata"),
        Unavailable => lang.text("当前宿主尚未提供此能力", "Unavailable on this host"),
    };
    column()
        .min_w_0()
        .gap(px(4.))
        .child(ui.text(description))
        .child(ui.caption(if cap.optional {
            crate::localized!(lang, "可选 · {}", "Optional · {}", cap.name)
        } else {
            cap.name.clone()
        }))
        .when_some(cap.reason.as_ref(), |el, reason| {
            el.child(ui.caption(crate::localized!(
                lang,
                "插件说明 · {reason}",
                "Plugin note · {reason}"
            )))
        })
}

pub(super) fn state(lang: synra_host::Language, ui: &Palette, card: &PluginCard) -> Div {
    if card.active {
        ui.status(lang.text("运行中", "Active"), Tone::Good)
    } else if card.failure.is_some() {
        ui.status(lang.text("加载失败", "Failed"), Tone::Warning)
    } else if card.enabled {
        ui.status(lang.text("本次暂停", "Paused"), Tone::Warning)
    } else if !card.approved {
        ui.status(lang.text("待授权", "Pending"), Tone::Warning)
    } else {
        ui.status(lang.text("已停用", "Disabled"), Tone::Neutral)
    }
}

pub(super) fn command(
    id: &'static str,
    label: &'static str,
    style: ButtonStyle,
    action: Act,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let ui = current(cx);
    ui.button(id, label, style)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.focus_page(window, cx);
            this.plugin_command(action.clone(), cx);
        }))
}

impl Workspace {
    pub(super) fn plugin_page(&self, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let Some(snapshot) = &self.live.snapshot else {
            return panel(ui)
                .flex_1()
                .p(px(20.))
                .child(ui.text(lang.text("设备服务尚未就绪", "Device service is not ready")));
        };
        let library = &snapshot.plugins;
        let mut area = panel(ui).flex_1().min_w_0().p(px(22.)).gap(px(14.));
        if let Some(error) = self.plugins.error.as_ref().or(library.error.as_ref()) {
            area = area.child(
                ui.text(error.clone())
                    .text_color(rgb(ui.danger))
                    .max_h(px(68.))
                    .overflow_hidden(),
            );
        }
        if let Some(notice) = &self.plugins.notice {
            area = area.child(ui.text(notice.clone()).text_color(rgb(ui.lilac)));
        }
        if !library.ready {
            area = area.child(ui.caption(lang.text("正在读取本机插件…", "Loading plugins…")));
        } else if let Some(review) = &library.review {
            area = area.child(self.package_review(review, cx));
        } else if let Some(download) = &self.plugins.download {
            let ticket = download.ticket.clone();
            area = area
                .child(title(ui, lang.text("下载并审核", "Download and review")))
                .child(ui.text(download.plugin.clone()).truncate());
            if ticket.cancelled() {
                area = area.child(ui.caption(lang.text(
                    "正在取消，等待当前操作结束…",
                    "Cancelling. Waiting for the current operation to finish…",
                )));
            } else {
                area = area.child(ui.caption(lang.text(
                    "正在下载并校验插件包，安装前会请你确认。",
                    "Downloading and verifying the package. Installation requires your approval.",
                ))).child(
                    ui.button("cancel-download", lang.text("取消下载", "Cancel download"), ButtonStyle::Quiet)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.cancel_download(&ticket, window, cx);
                        })),
                );
            }
        } else if let Some(key) = &self.plugins.choosing {
            area = area.child(self.sync_panel(snapshot, key, cx));
        } else if self.plugins.discovering() && !self.live.recovery.plugins_paused() {
            area = area.child(self.discovery(library, cx));
        } else if let Some(card) = self.installed.index.current(library) {
            if let Some(panel) = &self.plugins.inspection
                && panel.key == card.key
            {
                area = area.child(audit::report(panel, card, cx));
            } else {
                area = area.child(self.plugin_detail(card, cx));
            }
        } else if !library.installed.is_empty() || self.installed.index.filtered() {
            area = area.child(self.no_selection(cx));
        } else {
            area = area.child(empty(lang, ui, self.live.recovery.plugins_paused()));
        }
        div()
            .flex()
            .min_h_0()
            .flex_1()
            .gap(px(18.))
            .child(self.plugin_list(library, cx))
            .child(area)
    }
}

fn empty(lang: synra_host::Language, ui: &Palette, paused: bool) -> Div {
    column()
        .flex_1()
        .gap(px(14.))
        .justify_center()
        .items_center()
        .child(art::logo(ui))
        .child(title(
            ui,
            lang.text("还没有安装插件", "No plugins installed"),
        ))
        .when(!paused, |el| {
            el.child(ui.caption(lang.text(
                "选择本地 .synra 包，核对来源和权限后再安装。",
                "Choose a .synra file. Check its source and permissions before installing.",
            )))
        })
        .child(ui.caption(lang.text(
            "设备发现、配对和接收附件可以直接使用。",
            "Discovery, pairing and file reception are available without plugins.",
        )))
}
