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
mod pending;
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
    let requirement = if cap.optional {
        lang.text("可选", "Optional")
    } else {
        lang.text("必需", "Required")
    };
    column()
        .min_w_0()
        .gap(px(4.))
        .child(ui.readable(format!("description-{}", cap.name), description))
        .child(ui.note(
            format!("capability-{}", cap.name),
            format!("{requirement} · {}", cap.name),
        ))
        .when_some(cap.reason.as_ref(), |el, reason| {
            el.child(ui.note(
                format!("reason-{}", cap.name),
                crate::localized!(lang, "插件说明 · {reason}", "Plugin note · {reason}"),
            ))
        })
}

pub(super) fn state(lang: synra_host::Language, ui: &Palette, card: &PluginCard) -> Div {
    let (label, tone) = state_label(lang, card);
    ui.status(label, tone)
}

fn state_label(lang: synra_host::Language, card: &PluginCard) -> (&'static str, Tone) {
    use synra_host::PluginStatus::*;
    match card.status() {
        Running => (lang.text("运行中", "Active"), Tone::Good),
        Failed => (lang.text("加载失败", "Failed"), Tone::Warning),
        Paused => (lang.text("本次暂停", "Paused"), Tone::Warning),
        Pending => (lang.text("待授权", "Pending"), Tone::Warning),
        Disabled => (lang.text("已停用", "Disabled"), Tone::Neutral),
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
        let compact = self.layout.compact;
        let show_content = self.showing_plugin()
            || library.review.is_some()
            || self.plugins.download.is_some()
            || self.plugins.choosing.is_some()
            || self.plugins.discovering()
            || self.plugins.inspection.is_some();
        let pending = self.pending_packages(snapshot, cx);
        if self.plugins.pending_open {
            if let Some(panel) = pending {
                return panel;
            }
            self.plugins.pending_open = false;
        }
        if compact && !show_content {
            return Self::with_pending(pending, self.plugin_list(library, cx));
        }
        let mut area = panel(ui)
            .flex_1()
            .min_w_0()
            .p(px(if compact { 12. } else { 22. }))
            .gap(px(14.));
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
        let panes = synra_ui::split_view()
            .when(!compact, |el| el.child(self.plugin_list(library, cx)))
            .child(area);
        Self::with_pending(pending, panes)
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
