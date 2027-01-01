//! Trusted package management, separate from any guest-rendered view.
mod actions;
mod audit;
mod decisions;
pub(super) use decisions::{cancel, publisher_message};
mod detail;
mod discovery;
mod file;
mod installed;
mod outgoing;
mod permissions;
mod surface;
mod sync;
mod window;

use crate::viewport::{focus_row, scroll_for};
use gpui::Stateful;
use synra_host::{PackageReview, PluginAction as Act, PluginCard, PluginLibrary};

use super::*;

fn ability(lang: synra_host::Language, ui: &Palette, cap: &synra_host::Capability) -> Div {
    let description = cap.description(lang);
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
    use synra_host::PluginStatus::*;
    match card.status() {
        Running => ui.status(lang.text("运行中", "Active"), Tone::Good),
        Failed => ui.status(lang.text("加载失败", "Failed"), Tone::Warning),
        Paused => ui.status(lang.text("本次暂停", "Paused"), Tone::Warning),
        Pending => ui.status(lang.text("待授权", "Pending"), Tone::Warning),
        Disabled => ui.status(lang.text("已停用", "Disabled"), Tone::Neutral),
    }
}

pub(super) fn command(
    id: &'static str,
    label: &'static str,
    style: ButtonStyle,
    action: Act,
    cx: &mut Context<Workspace>,
) -> synra_ui::Button {
    let ui = current(cx);
    ui.button(id, label, style)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.focus_page(window, cx);
            this.plugin_command(action.clone(), cx);
        }))
}

impl Workspace {
    pub(super) fn plugin_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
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
        if let Some(task) = snapshot
            .transfers
            .iter()
            .find(|t| t.is_plugin() && t.status.awaiting() && t.deferred)
        {
            area = area.child(
                column()
                    .id("pending-package")
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .child(self.transfer_card(task, false, cx)),
            );
        } else if let Some(task) = snapshot
            .transfers
            .iter()
            .find(|t| t.is_plugin() && !t.status.active())
        {
            area = area.child(super::transfer::history(task, cx));
        }
        if !library.ready {
            area = area.child(ui.caption(lang.text("正在读取本机插件…", "Loading plugins…")));
        } else if let Some(review) = &library.review {
            self.plugins.scroll = scroll_for(window, format!("review-{}", review.request));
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
            self.plugins.scroll = scroll_for(window, "sync-targets");
            area = area.child(self.sync_panel(snapshot, key, cx));
        } else if self.plugins.discovering() && !self.live.recovery.plugins_paused() {
            self.plugins.scroll = scroll_for(window, "discovered");
            area = area.child(self.discovery(library, cx));
        } else if let Some(card) = self.installed.index.current(library) {
            if let Some(panel) = &self.plugins.inspection
                && panel.key == card.key
            {
                let page = panel.report.as_ref().map_or(0, |r| r.page);
                self.plugins.scroll = scroll_for(window, ("audit-entries", page as usize));
                area = area.child(audit::report(panel, card, &self.plugins.scroll, cx));
            } else {
                let editing = self.plugins.draft.is_some();
                self.plugins.scroll = scroll_for(
                    window,
                    format!("detail-{}-{}-{editing}", card.key.id, card.key.revision),
                );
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
        .child(art::Icon::Plugins.tile(ui))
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
