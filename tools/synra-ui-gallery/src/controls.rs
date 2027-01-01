use crate::{
    gallery::Gallery,
    scenario::{Command, Modal},
};
use gpui::{prelude::*, *};
use synra_ui::{column, palette::current, row};

#[cfg(feature = "base")]
pub type Editor = gpui_base::input::InputState;
#[cfg(not(feature = "base"))]
pub type Editor = synra_ui::TextField;

pub fn editor(_w: &mut Window, cx: &mut App) -> Entity<Editor> {
    #[cfg(feature = "base")]
    return cx.new(|cx| Editor::new(_w, cx).default_value("Desk"));
    #[cfg(not(feature = "base"))]
    cx.new(|cx| Editor::edit("Device", 32, "Desk", cx))
}

impl Gallery {
    pub fn draft(&self, cx: &App) -> Option<String> {
        let field = self.editor.read(cx);
        #[cfg(feature = "base")]
        return (!field.is_composing()).then(|| field.value().to_string());
        #[cfg(not(feature = "base"))]
        field.valid_text().map(str::to_owned)
    }

    pub fn input(&self, cx: &App) -> AnyElement {
        #[cfg(feature = "base")]
        return div()
            .bg(rgb(current(cx).raised))
            .p_2()
            .rounded_md()
            .child(gpui_base::Input::new(&self.editor))
            .into_any_element();
        #[cfg(not(feature = "base"))]
        {
            let _ = cx;
            self.editor.clone().into_any_element()
        }
    }

    pub fn action(
        &self,
        id: &'static str,
        label: &'static str,
        cmd: Command,
        handle: &FocusHandle,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = current(cx);
        let blocked = matches!(cmd, Command::Register | Command::Send | Command::Save)
            && self.state.disabled();
        let waiting = blocked && self.state.pending.is_some();
        let busy = self.tr("等待响应…", "Waiting…");
        let click = cx.listener(move |this, _, w, cx| this.execute(cmd, w, cx));
        #[cfg(not(feature = "base"))]
        {
            use synra_ui::ButtonStyle;
            let style = if blocked {
                ButtonStyle::Disabled
            } else {
                ButtonStyle::Primary
            };
            palette
                .button(id, label, style)
                .track_focus(handle)
                .tab_stop(true)
                .when(waiting, |b| b.loading(busy))
                .on_click(click)
                .into_any_element()
        }
        #[cfg(feature = "base")]
        {
            let text = if waiting { busy } else { label };
            // Base keeps the pending press across disabled frames under the
            // same ID. Retire the inactive frame just as Synra UI does.
            gpui_base::Button::new((id, usize::from(blocked)))
                .track_focus(handle)
                .tab_stop(true)
                .disabled(blocked)
                .accessibility_label(text)
                .px_3()
                .py_2()
                .rounded_md()
                .bg(rgb(if blocked {
                    palette.raised
                } else {
                    palette.primary
                }))
                .text_color(rgb(if blocked {
                    palette.muted
                } else {
                    palette.on_primary
                }))
                .focus_visible(|s| s.border_2().border_color(rgb(palette.lilac)))
                .child(text)
                .on_click(click)
                .into_any_element()
        }
    }

    pub fn chooser(&self, cx: &Context<Self>) -> AnyElement {
        let p = current(cx);
        let s = &self.state;
        let label = format!("{}  ·  {}   ▾", self.tr("目标设备", "Target"), s.selected);
        let mut items = column()
            .id("options")
            .w(px(192.))
            .bg(rgb(p.raised))
            .p_1()
            .gap_1()
            .rounded_md()
            .track_focus(&self.list);
        for &id in &s.order {
            let name = if id == 'A' { "Desk" } else { "Studio" };
            let style = if s.preview == Some(id) {
                synra_ui::ButtonStyle::Selected
            } else {
                synra_ui::ButtonStyle::Quiet
            };
            items = items.child(
                p.button(
                    SharedString::from(format!("pick-{id}")),
                    format!("{id}   {name}"),
                    style,
                )
                .on_click(
                    cx.listener(move |this, _, w, cx| this.execute(Command::Pick(id), w, cx)),
                ),
            );
        }
        #[cfg(not(feature = "base"))]
        {
            column()
                .gap_1()
                .child(
                    p.button("target", label, synra_ui::ButtonStyle::Selected)
                        .track_focus(&self.trigger)
                        .tab_stop(true)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.execute(Command::Toggle, w, cx)),
                        ),
                )
                .when(s.open, |panel| panel.child(items))
                .into_any_element()
        }
        #[cfg(feature = "base")]
        {
            let view = cx.weak_entity();
            let select = gpui_base::Select::new("target")
                .open(s.open)
                .focus_handle(&self.trigger)
                .content_focus_handle(&self.list)
                .accessibility_label("Target")
                .accessibility_value(label.clone())
                .on_open_change(move |open, w, cx| {
                    let _ = view.update(cx, |v, cx| v.open(open, w, cx));
                })
                .child(div().bg(rgb(p.selected)).p_2().rounded_md().child(label));
            gpui_base::Popover::new("picker")
                .open(s.open)
                .trigger_with(move |_, _, _| select.into_any_element())
                .track_focus(&self.list)
                .on_open_change(cx.listener(|v, open, w, cx| v.open(*open, w, cx)))
                .content(move |_, _, _| items)
                .into_any_element()
        }
    }

    pub fn dialog(&self, kind: Modal, cx: &mut Context<Self>) -> AnyElement {
        let p = current(cx);
        let pair = kind == Modal::Pair;
        let title = if pair {
            self.tr("允许 C 配对？", "Pair with C?")
        } else {
            self.tr("搜索", "Search")
        };
        let panel = column()
            .w(px(320.))
            .rounded_lg()
            .bg(rgb(p.surface))
            .p_5()
            .gap_4()
            .child(p.text(title))
            .child(
                row()
                    .gap_2()
                    .child(self.action(
                        if pair { "reject" } else { "back" },
                        self.tr("取消", "Cancel"),
                        Command::Reject,
                        &self.reject,
                        cx,
                    ))
                    .child(self.action(
                        if pair { "accept" } else { "confirm" },
                        self.tr("确认", "Confirm"),
                        Command::Accept,
                        &self.accept,
                        cx,
                    )),
            )
            .when(!pair, |panel| {
                panel.child(self.tool(self.tr("模拟配对到达", "Inject pairing"), Command::Pair, cx))
            })
            .when(pair && self.state.search_open, |panel| {
                panel.child(self.tool(
                    self.tr("旧弹窗关闭", "Close older dialog"),
                    Command::CloseSearch,
                    cx,
                ))
            });
        #[cfg(not(feature = "base"))]
        return synra_ui::overlay::modal_layer(panel.id("modal").track_focus(&self.neutral))
            .into_any_element();
        #[cfg(feature = "base")]
        {
            let view = cx.weak_entity();
            gpui_base::Dialog::new(cx)
                .open(true)
                .focus_handle(self.neutral.clone())
                .stacked_layer(usize::from(pair), 0, true)
                .close_on_backdrop_press(false)
                // Neutral Enter must not dismiss the pending pairing decision.
                .on_ok(|_, _, _| false)
                .accessibility_label(title)
                .backdrop(div().size_full().bg(rgba(0x09071499)))
                .popup(panel)
                .on_open_change(move |open, _, w, cx| {
                    if !open {
                        let _ = view.update(cx, |v, cx| {
                            if v.state.modal == Some(kind) {
                                v.execute(Command::Reject, w, cx)
                            }
                        });
                    }
                })
                .into_any_element()
        }
    }
}
