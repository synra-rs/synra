mod browser;
mod detail;
mod device_dialog;
mod event_dialog;
mod feedback;
mod footer;
mod frame;
mod home;
mod incoming;
pub(crate) use incoming::Incoming;
mod navigation;
mod opening;
mod pairing;
mod plugins;
mod pointer;
mod recovery;
mod requests;
mod search;
mod settings;
mod transfer;

use crate::{
    art,
    workspace::{Page, Workspace},
};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use synra_host::{Catalog, DeviceCard};
use synra_ui::{ButtonStyle, Tone, column, overlay::modal_layer, palette::*, row};

pub const ROW_HEIGHT: f32 = 72.;

fn trust(card: &DeviceCard, lang: synra_host::Language) -> (&'static str, Tone) {
    if card.blocked {
        (lang.text("已屏蔽", "Blocked"), Tone::Warning)
    } else if card.paired {
        (lang.text("已配对", "Paired"), Tone::Good)
    } else {
        (lang.text("未配对", "Unpaired"), Tone::Neutral)
    }
}

fn expansion(lang: synra_host::Language) -> [&'static str; 2] {
    [
        lang.text("已折叠", "Collapsed"),
        lang.text("已展开", "Expanded"),
    ]
}

fn panel(ui: &Palette) -> Div {
    ui.panel()
}

fn title(ui: &Palette, value: impl Into<gpui::SharedString>) -> Div {
    ui.text(value)
        .text_size(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
}

fn option(selected: bool) -> ButtonStyle {
    if selected {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Quiet
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.layout = crate::layout::Layout::read(window);
        let compact = self.layout.compact;
        if self.page != Page::Devices
            || (compact && !self.showing_device())
            || self
                .expanded_device
                .is_some_and(|id| !self.devices.is_selected(id))
        {
            self.expanded_device = None;
        }
        let lang = crate::language::language(cx);
        let ui = current(cx);
        #[cfg(windows)]
        if self.controls.as_ref().is_some_and(|c| c.signals.stopping()) {
            return column()
                .size_full()
                .items_center()
                .justify_center()
                .bg(rgb(ui.screen))
                .child(ui.caption(lang.text("正在关闭设备服务…", "Stopping device services…")));
        }
        if let Some(page) = &self.embedded {
            return div().size_full().child(page.clone());
        }
        if self.guest.is_some() {
            let root = self.guest_window(window, cx);
            return self.incoming_layer(root, window, cx);
        }
        if self.live.incoming.is_none() {
            self.follow_device_focus(window, cx);
        }
        if self.palette.is_some() && !self.can_search() {
            self.close_palette(window, cx);
        }
        let width = f32::from(window.viewport_size().width);
        let navigation = self.sidebar(width, cx);
        let tiny = self.layout.height < 330.;
        let mut root = column()
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .flex_1()
            .min_w_0()
            .h_full()
            .max_w(px(if self.page == Page::Home && self.show_overview() {
                920.
            } else {
                1240.
            }))
            .px(px(if compact {
                12.
            } else if width < 1000. {
                16.
            } else if width < 1100. {
                24.
            } else {
                36.
            }))
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .child(if tiny {
                row()
                    .child(self.heading(cx).flex_1().min_w_0())
                    .child(self.footer(lang, cx).flex_1().min_w_0())
            } else {
                self.heading(cx)
            })
            .children(self.recovery_banner(cx));
        self.refresh_open(cx);
        let request = self.request_layer(cx);
        if self.page == Page::Home {
            root = root.child(self.home(compact || window.viewport_size().height < px(706.), cx));
            if !self.home_model.marked_ready
                && self.live.snapshot.is_some()
                && let crate::Source::Live(_, slot) = &self.source
                && let Some(host) = slot.get()
            {
                self.home_model.marked_ready = true;
                let journal = host.diagnostics();
                window.on_next_frame(move |_, _| journal.mark_home_ready());
            }
        } else if self.page == Page::Settings {
            root = root.child(self.settings_page(window, cx));
        } else if self.page == Page::Plugins {
            root = root.child(self.plugin_page(window, cx));
        } else if let Some(preview) = &self.preview {
            root = root.child(preview.render(window, cx));
        } else {
            let detail = self.showing_device();
            root = root.child(
                synra_ui::split_view()
                    .when(!compact || !detail, |el| el.child(self.browser(cx)))
                    .when(!compact || detail, |el| el.child(self.detail(cx))),
            );
        }
        let root = div()
            .flex()
            .size_full()
            .bg(rgb(ui.screen))
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .capture_key_down(cx.listener(Self::emergency_key))
            .on_key_down(cx.listener(Self::key))
            .when(compact, |el| el.flex_col_reverse())
            .child(navigation)
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .justify_center()
                    .child(
                        root.relative()
                            .children(request)
                            .when(!tiny, |body| body.child(self.footer(lang, cx))),
                    ),
            );
        let root = self.workspace_actions(root, cx);
        #[cfg(windows)]
        let root = root.when(matches!(self.source, crate::Source::Live(..)), |root| {
            root.on_drop(cx.listener(|this, files: &gpui::ExternalPaths, _, cx| {
                if this.live.incoming.is_none()
                    && this.palette.is_none()
                    && this.live.confirm.is_none()
                    && this.settings.event.is_none()
                {
                    this.drop_package(files.paths(), cx);
                }
            }))
        });
        let root = if let Some(dialog) = &self.live.confirm {
            root.child(self.device_dialog(dialog, cx))
        } else if let Some(dialog) = &self.settings.event {
            root.child(dialog.view.clone())
        } else if let Some(palette) = &mut self.palette {
            palette.painted = true;
            root.child(self.search_overlay(cx))
        } else {
            root
        };
        self.incoming_layer(root, window, cx)
    }
}
