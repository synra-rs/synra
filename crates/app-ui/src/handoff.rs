//! OS intents carry capabilities, never a path or URI supplied to a plugin.
//! Resolving a document requires a fresh click and a live, unambiguous handler.
use crate::{Workspace, model::search::Target, workspace::Page};
use gpui::{App, Context, Div, Window, prelude::*, px};
use std::path::PathBuf;
use synra_host::{Activation, PluginCard, PluginKey, RequestId};
use synra_ui::{ButtonStyle, palette::current, row};

pub type Import = Box<dyn FnOnce() -> Option<PathBuf> + Send>;

pub enum Intent {
    Link(String),
    Text(String),
    Install(Import),
    Share(Import),
    Invalid,
}

mod queue;
pub(crate) use queue::Links;
use queue::Pending;
pub use queue::{Receiver, Sender, channel, listen};

fn handler(card: &PluginCard) -> bool {
    card.active
        && card.has_view
        && card.shares_files
        && card
            .capabilities
            .iter()
            .any(|p| p.name == "file:transfer:send" && p.granted)
}

fn take(cx: &mut App, id: RequestId) -> Option<Intent> {
    let result = cx.global_mut::<Pending>().consume(id)?;
    cx.refresh_windows();
    Some(result)
}

#[derive(Clone)]
enum Action {
    Review,

    Open(Option<PluginKey>),
    Send(Activation),
}

impl Workspace {
    fn accepts_handoff(&self) -> bool {
        self.can_search()
            && self.palette.is_none()
            && self.settings.editor.is_none()
            && self.live.incoming.is_none()
            && self.embedded.is_none()
            && !self.plugins.busy()
            && self.plugins.inspection.is_none()
            && self.guest.as_ref().is_none_or(|guest| guest.active)
    }

    pub(crate) fn external_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let queue = cx.try_global::<Pending>()?.visible()?;
        let (id, intent, _) = queue.front()?;
        if !self.accepts_handoff() {
            return None;
        }
        let id = *id;
        let lang = crate::language::language(cx);
        let snapshot = self.live.snapshot.as_ref()?;
        let guest = self.guest.is_some();
        let (text, action): (String, _) = match intent {
            Intent::Install(_) if !guest => (
                lang.text("外部插件包", "External package").into(),
                Some((lang.text("审核", "Review"), Action::Review)),
            ),
            Intent::Share(_) if !guest => {
                let mut choices = snapshot
                    .plugins
                    .installed
                    .iter()
                    .filter(|card| handler(card));
                let choice = choices
                    .next()
                    .filter(|_| choices.next().is_none())
                    .map(|card| card.key.clone());
                (
                    lang.text("收到文件分享", "Shared file").into(),
                    Some((lang.text("选择插件", "Choose plugin"), Action::Open(choice))),
                )
            }
            Intent::Share(_) => {
                let event = self
                    .guest_binding()
                    .filter(|(_, card, _)| handler(card))
                    .and_then(|_| self.plugins.surface.as_ref()?.shared_file_activation());
                if let Some(event) = event {
                    (
                        lang.text("系统分享", "Shared file").into(),
                        Some((lang.text("预览发送", "Review send"), Action::Send(event))),
                    )
                } else {
                    (
                        lang.text(
                            "请在支持分享的插件中选择在线设备",
                            "Select an online device in a compatible plugin",
                        )
                        .into(),
                        None,
                    )
                }
            }
            Intent::Invalid => (
                lang.text("无法打开外部请求", "Cannot open request").into(),
                None,
            ),
            _ => return None,
        };
        let ui = current(cx);
        Some(
            row()
                .gap(px(4.))
                .flex_none()
                .min_h(px(44.))
                .child(
                    ui.caption(text.clone())
                        .id("external-message")
                        .role(gpui::Role::Status)
                        .aria_label(text)
                        .flex_1()
                        .min_w_0(),
                )
                .when_some(action, |el, (name, action)| {
                    el.child(
                        ui.button("external-act", name, ButtonStyle::Selected)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.resolve_handoff(id, action.clone(), w, cx)
                            })),
                    )
                })
                .child(
                    ui.button(
                        "external-cancel",
                        lang.text("忽略", "Dismiss"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(move |_, _, cx| {
                        take(cx, id);
                    }),
                ),
        )
    }

    fn resolve_handoff(
        &mut self,
        id: RequestId,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_handoff()
            || cx
                .global::<Pending>()
                .visible()
                .and_then(|q| q.front())
                .is_none_or(|item| item.0 != id)
        {
            return;
        }
        match action {
            Action::Open(plugin) if self.guest.is_none() => {
                if let Some(key) = plugin {
                    self.follow_target(Target::Plugin(key.clone()), w, cx);
                    self.open_surface(key, w, cx);
                } else {
                    self.follow_target(Target::Page(Page::Plugins), w, cx);
                }
            }
            Action::Review if self.guest.is_none() => {
                if let Some(Intent::Install(import)) = take(cx, id) {
                    self.follow_target(Target::Page(Page::Plugins), w, cx);
                    self.review_selection(import, cx);
                }
            }
            Action::Send(event) => {
                if !self
                    .guest_binding()
                    .is_some_and(|(_, card, session)| handler(card) && session.accepts(&event))
                {
                    return;
                }
                if let Some(page) = &mut self.plugins.surface
                    && let Ok(Some(request)) = page.begin_file(&event)
                    && let Some(Intent::Share(import)) = take(cx, id)
                {
                    self.accept_selection(request, Some(import), cx);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
