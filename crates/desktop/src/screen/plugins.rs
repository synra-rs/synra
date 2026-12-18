//! Trusted package management, separate from any guest-rendered view.
mod decisions;
mod detail;
mod file;
mod permissions;
mod surface;
mod sync;

use gpui::Stateful;
use synra_host::{PackageReview, PluginAction as Act, PluginCard, PluginLibrary};

use super::*;

fn ability(ui: &Palette, cap: &synra_host::Capability) -> Div {
    use synra_host::CapabilityKind::*;
    let description = match cap.kind {
        ReadLocal => "读取此插件的本地数据",
        WriteLocal => "写入和删除此插件的本地数据",
        LocalStorage => "读写此插件的本地数据",
        Devices => "查看未屏蔽的已配对设备",
        Send => "与指定范围内的已配对设备通讯",
        Input => "在手机前台请求远端输入，需要两端确认",
        ControlPointer => "接收远端指针操作，每次连接仍需你在本机同意",
        SendFile => "发送你为指定设备选择的文件，或取消本插件的发送",
        ReadTransfer => "读取本插件的发送进度和结果",
        Emit => "在本机发布此插件声明的事件",
        Subscribe => "接收本机及已配对设备发来的匹配事件",
        WatchDevices => "接收已配对设备的变化提醒，需要设备列表权限",
        Log => "记录插件日志元数据",
        Unavailable => "当前宿主尚未提供此能力",
    };
    column()
        .min_w_0()
        .gap(px(4.))
        .child(ui.text(description))
        .child(ui.caption(if cap.optional {
            format!("可选 · {}", cap.name)
        } else {
            cap.name.clone()
        }))
        .when_some(cap.reason.as_ref(), |el, reason| {
            el.child(ui.caption(format!("插件说明 · {reason}")))
        })
}

fn state(ui: &Palette, card: &PluginCard) -> Div {
    if card.active {
        ui.status("运行中", Tone::Good)
    } else if card.failure.is_some() {
        ui.status("加载失败", Tone::Warning)
    } else if card.enabled {
        ui.status("本次暂停", Tone::Warning)
    } else if !card.approved {
        ui.status("待授权", Tone::Warning)
    } else {
        ui.status("已停用", Tone::Neutral)
    }
}

fn command(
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
        let ui = current(cx);
        let Some(snapshot) = &self.live.snapshot else {
            return panel(ui)
                .flex_1()
                .p(px(20.))
                .child(ui.text("设备服务尚未就绪"));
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
            area = area.child(ui.caption("正在读取本机插件…"));
        } else if let Some(review) = &library.review {
            area = area.child(self.package_review(review, cx));
        } else if let Some(key) = &self.plugins.choosing {
            area = area.child(self.sync_panel(snapshot, key, cx));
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
            area = area.child(empty(ui, self.live.recovery.plugins_paused()));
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
                let current = Some(&card.key) == selected && library.review.is_none();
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
                            this.plugins.selected = Some(id.clone());
                            this.plugins.clear_draft();
                            this.plugins.error = None;
                            cx.notify();
                        }))
                    }))
                    .child(state(ui, card))
            }));
        panel(ui)
            .w(px(300.))
            .flex_none()
            .p(px(20.))
            .gap(px(16.))
            .child(
                row()
                    .justify_between()
                    .child(title(ui, "插件"))
                    .child(ui.caption(format!("已安装 {} 个", library.installed.len()))),
            )
            .when(
                !self.live.recovery.plugins_paused()
                    && !busy
                    && library.ready
                    && library.review.is_none(),
                |el| {
                    el.child(
                        ui.button("pick-package", "选择插件包", ButtonStyle::Selected)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.choose_plugin(window, cx)),
                            ),
                    )
                },
            )
            .when(busy, |el| el.child(ui.caption("正在处理插件请求…")))
            .child(rows)
            .child(ui.caption("本地安装 · .synra"))
    }
}

fn empty(ui: &Palette, paused: bool) -> Div {
    column()
        .flex_1()
        .gap(px(14.))
        .justify_center()
        .items_center()
        .child(art::logo(ui))
        .child(title(ui, "还没有安装插件"))
        .when(!paused, |el| {
            el.child(ui.caption("选择本地 .synra 包，核对来源和权限后再安装。"))
        })
        .child(ui.caption("设备发现、配对和接收附件可以直接使用。"))
}
