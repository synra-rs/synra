mod browser;
mod detail;
mod device_dialog;
mod event_dialog;
mod footer;
mod home;
mod incoming;
pub(crate) use incoming::Incoming;
mod navigation;
#[cfg(windows)]
mod opening;
mod pairing;
mod plugins;
mod pointer;
mod recovery;
mod search;
mod settings;
mod transfer;

use crate::{
    art,
    workspace::{Page, Workspace},
};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use synra_host::{Catalog, DeviceCard};
use synra_ui::{ButtonStyle, Tone, column, palette::*, row};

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

fn modal_layer(modal: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(0x09071499))
        .occlude()
        .child(modal)
}

fn panel(ui: &Palette) -> Div {
    column()
        .min_h_0()
        .bg(rgb(ui.surface))
        .border_1()
        .border_color(rgb(ui.line))
        .rounded(px(14.))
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
        let sidebar = self.sidebar(width, cx);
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
            .px(px(if width < 1000. {
                16.
            } else if width < 1100. {
                24.
            } else {
                36.
            }))
            .bg(rgb(ui.screen))
            .text_color(rgb(ui.ink))
            .child(
                row()
                    .flex_none()
                    .h(px(if window.viewport_size().height < px(690.) {
                        62.
                    } else {
                        82.
                    }))
                    .gap(px(12.))
                    .child(
                        title(ui, self.page.label(lang))
                            .text_size(px(30.))
                            .font_weight(FontWeight::BOLD),
                    )
                    .when(self.page == Page::Home && self.live.inbox.is_none(), |el| {
                        el.child(div().flex_1()).child(
                            ui.button(
                                "open-inbox",
                                lang.text("收件箱", "Inbox"),
                                ButtonStyle::Quiet,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.browse_inbox(crate::live::inbox::Browse::First, w, cx)
                            })),
                        )
                    }),
            )
            .when_some(self.search_notice, |el, text| {
                el.child(ui.caption(text).text_color(rgb(ui.warn)))
            })
            .children(self.recovery_banner(cx));
        if let Some(banner) = self.pointer_banner(cx) {
            root = root.child(banner);
        }
        #[cfg(windows)]
        if matches!(self.source, crate::Source::Live(..)) {
            root = root
                .children(self.drop_warning(cx))
                .children(self.open_banner(cx));
        }
        root = self.transfer_banner(root, cx);
        if self.page == Page::Home {
            root = root.child(self.home(window.viewport_size().height < px(706.), cx));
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
            root = root.child(
                div()
                    .flex()
                    .min_h_0()
                    .flex_1()
                    .gap(px(18.))
                    .child(self.browser(cx))
                    .child(self.detail(cx)),
            );
        }
        let root = div()
            .flex()
            .size_full()
            .bg(rgb(ui.screen))
            .when(cfg!(windows), |el| el.font_family("Microsoft YaHei UI"))
            .on_key_down(cx.listener(Self::key))
            .child(sidebar)
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .flex_1()
                    .justify_center()
                    .child(root.child(self.footer(ui, lang))),
            );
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
        if let Some(dialog) = &self.live.confirm {
            return root.child(self.device_dialog(dialog, cx));
        }
        if let Some(dialog) = &self.settings.event {
            return root.child(self.event_dialog(dialog, cx));
        }
        if let Some(palette) = &mut self.palette {
            palette.painted = true;
            root.child(self.search_overlay(cx))
        } else {
            self.incoming_layer(root, window, cx)
        }
    }
}

fn shortcut_label(entry: &synra_host::Shortcut) -> String {
    use synra_host::ActionIcon;
    let glyph = match entry.icon {
        ActionIcon::Application => "▣",
        ActionIcon::ArrowLeftRight => "⇄",
        ActionIcon::Inbox => "⇩",
        ActionIcon::Keyboard => "⌨",
    };
    format!("{glyph}  {}", entry.title)
}
