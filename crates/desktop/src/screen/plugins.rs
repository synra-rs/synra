//! Trusted package management, separate from any guest-rendered view.
mod decisions;
pub(super) use decisions::{cancel, publisher_message};
mod detail;
mod discovery;
mod file;
mod permissions;
mod surface;
mod sync;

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

fn state(lang: synra_host::Language, ui: &Palette, card: &PluginCard) -> Div {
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
        } else if let Some(key) = &self.plugins.choosing {
            area = area.child(self.sync_panel(snapshot, key, cx));
        } else if self.plugins.discovering() && !self.live.recovery.plugins_paused() {
            area = area.child(self.discovery(library, cx));
        } else if let Some(card) = self.plugins.current(library) {
            if let Some(page) = &self.plugins.surface
                && card.key == *page.key()
                && card.active
                && let Some(session) = page.session()
            {
                area = area.child(if let Some(choice) = &self.plugins.file {
                    file::confirmation(card, choice, cx)
                } else {
                    self.surface(card, session, cx)
                });
            } else {
                area = area.child(self.plugin_detail(card, cx));
            }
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

    fn plugin_list(&self, library: &PluginLibrary, cx: &mut Context<Self>) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let busy = self.plugins.busy();
        let selected = self.plugins.current(library).map(|card| &card.key);
        let rows = column()
            .id("installed-plugins")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .gap(px(10.))
            .children(library.installed.iter().map(|card| {
                let id = card.key.id.to_string();
                let current = !self.plugins.discovering()
                    && Some(&card.key) == selected
                    && library.review.is_none();
                let style = if library.review.is_some() || busy {
                    ButtonStyle::Disabled
                } else {
                    option(current)
                };
                let item = ui
                    .button(format!("plugin-{id}"), card.title.clone(), style)
                    .justify_start()
                    .overflow_hidden()
                    .flex_1()
                    .min_w_0()
                    .aria_label(format!("{} · {id}", card.title));
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(item.when(!busy && library.review.is_none(), |el| {
                        el.on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_page(window, cx);
                            this.plugins.show_installed();
                            this.plugins.selected = Some(id.clone());
                            this.plugins.clear_draft();
                            this.plugins.error = None;
                            cx.notify();
                        }))
                    }))
                    .child(state(lang, ui, card))
            }));
        panel(ui)
            .w(px(300.))
            .flex_none()
            .p(px(20.))
            .gap(px(16.))
            .child(
                row()
                    .justify_between()
                    .child(title(ui, lang.text("插件", "Plugins")))
                    .child(ui.caption(crate::localized!(
                        lang,
                        "已安装 {} 个",
                        "{} installed",
                        library.installed.len()
                    ))),
            )
            .when(
                !self.live.recovery.plugins_paused()
                    && !busy
                    && library.ready
                    && library.review.is_none(),
                |el| {
                    el.child(
                        ui.button(
                            "pick-package",
                            lang.text("选择插件包", "Choose package"),
                            option(!self.plugins.discovering()),
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.choose_plugin(window, cx)),
                        ),
                    )
                    .child(
                        ui.button(
                            "discover-plugins",
                            lang.text("发现插件", "Discover plugins"),
                            option(self.plugins.discovering()),
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_discovery(window, cx)),
                        ),
                    )
                },
            )
            .when(busy, |el| {
                el.child(ui.caption(lang.text("正在处理插件请求…", "Working on plugin request…")))
            })
            .child(rows)
            .child(ui.caption(lang.text("本地安装 · .synra", "Local package · .synra")))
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
