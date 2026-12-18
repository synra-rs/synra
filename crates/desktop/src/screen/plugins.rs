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

fn ability(cap: &synra_host::Capability) -> Div {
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
        .child(text(description))
        .child(caption(if cap.optional {
            format!("可选 · {}", cap.name)
        } else {
            cap.name.clone()
        }))
        .when_some(cap.reason.as_ref(), |el, reason| {
            el.child(caption(format!("插件说明 · {reason}")))
        })
}

fn state(card: &PluginCard) -> Div {
    if card.active {
        status("运行中", Tone::Good)
    } else if card.failure.is_some() {
        status("加载失败", Tone::Warning)
    } else if !card.approved {
        status("待授权", Tone::Warning)
    } else {
        status("已停用", Tone::Neutral)
    }
}

fn command(
    id: &'static str,
    label: &'static str,
    style: ButtonStyle,
    action: Act,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    button(id, label, style).on_click(cx.listener(move |this, _, window, cx| {
        this.focus_page(window, cx);
        this.plugin_command(action.clone(), cx);
    }))
}

impl Workspace {
    pub(super) fn plugin_page(&self, cx: &mut Context<Self>) -> Div {
        let Some(snapshot) = &self.live.snapshot else {
            return panel().flex_1().p(px(20.)).child(text("设备服务尚未就绪"));
        };
        let library = &snapshot.plugins;
        let mut area = panel().flex_1().min_w_0().p(px(22.)).gap(px(14.));
        if let Some(error) = self.plugins.error.as_ref().or(library.error.as_ref()) {
            area = area.child(
                text(error.clone())
                    .text_color(rgb(DANGER))
                    .max_h(px(68.))
                    .overflow_hidden(),
            );
        }
        if let Some(notice) = &self.plugins.notice {
            area = area.child(text(notice.clone()).text_color(rgb(LILAC)));
        }
        if !library.ready {
            area = area.child(caption("正在读取本机插件…"));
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
            area = area.child(empty());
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
                let item = button(format!("plugin-{id}"), card.title.clone(), style)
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
                    .child(state(card))
            }));
        panel()
            .w(px(300.))
            .flex_none()
            .p(px(20.))
            .gap(px(16.))
            .child(
                row()
                    .justify_between()
                    .child(title("插件"))
                    .child(caption(format!("已安装 {} 个", library.installed.len()))),
            )
            .when(!busy && library.ready && library.review.is_none(), |el| {
                el.child(
                    button("pick-package", "选择插件包", ButtonStyle::Selected).on_click(
                        cx.listener(|this, _, window, cx| this.choose_plugin(window, cx)),
                    ),
                )
            })
            .when(busy, |el| el.child(caption("正在处理插件请求…")))
            .child(rows)
            .child(caption("本地安装 · .synra"))
    }
}

fn empty() -> Div {
    column()
        .flex_1()
        .gap(px(14.))
        .justify_center()
        .items_center()
        .child(art::logo())
        .child(title("还没有安装插件"))
        .child(caption("选择本地 .synra 包，核对来源和权限后再安装。"))
        .child(caption("设备发现、配对和接收附件可以直接使用。"))
}
