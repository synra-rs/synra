//! OS intents carry capabilities, never a path or URI supplied to a plugin.
//! Resolving a document requires a fresh click and a live, unambiguous handler.
use crate::{Workspace, model::search::Target, workspace::Page};
use gpui::{App, Context, Div, Global, Window, prelude::*, px};
use std::{collections::VecDeque, path::PathBuf};
use synra_host::{Activation, DeviceId, PluginCard, PluginKey, RequestId};
use synra_ui::{ButtonStyle, palette::current, row};

pub type Import = Box<dyn FnOnce() -> Option<PathBuf> + Send>;

pub enum Intent {
    Device(DeviceId),
    Install(Import),
    Share(Import),
    Invalid,
}

#[derive(Default)]
struct Pending(VecDeque<(RequestId, Intent)>);
impl Global for Pending {}

#[derive(Clone)]
pub struct Sender(async_channel::Sender<Vec<Intent>>);

impl Sender {
    pub fn send(&self, batch: Vec<Intent>) -> bool {
        (1..=8).contains(&batch.len()) && self.0.try_send(batch).is_ok()
    }
}

pub struct Receiver(async_channel::Receiver<Vec<Intent>>);

pub fn channel() -> (Sender, Receiver) {
    let (tx, rx) = async_channel::bounded(8);
    (Sender(tx), Receiver(rx))
}

pub fn listen(cx: &mut App, receiver: &Receiver) {
    let rx = receiver.0.clone();
    cx.spawn(async move |cx| {
        while let Ok(batch) = rx.recv().await {
            cx.update(|cx| {
                let pending = &mut cx.default_global::<Pending>().0;
                if pending.len() + batch.len() <= 8 {
                    pending.extend(batch.into_iter().map(|intent| (RequestId::new(), intent)));
                } else if !pending.iter().any(|(_, v)| matches!(v, Intent::Invalid)) {
                    pending.push_back((RequestId::new(), Intent::Invalid));
                }
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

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
    let queue = &mut cx.global_mut::<Pending>().0;
    if queue.front()?.0 != id {
        return None;
    }
    let result = queue.pop_front()?.1;
    cx.refresh_windows();
    Some(result)
}

#[derive(Clone)]
enum Action {
    Review,
    Show(DeviceId),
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
        let queue = &cx.try_global::<Pending>()?.0;
        let (id, intent) = queue.front()?;
        if !self.accepts_handoff() {
            return None;
        }
        let id = *id;
        let lang = crate::language::language(cx);
        let snapshot = self.live.snapshot.as_ref()?;
        let guest = self.guest.is_some();
        let (text, action) = match intent {
            Intent::Device(device) if !guest => {
                if let Some(card) = snapshot.devices.iter().find(|d| d.device_id == *device) {
                    (
                        card.display_name.clone(),
                        Some((lang.text("查看设备", "View device"), Action::Show(*device))),
                    )
                } else {
                    (
                        lang.text(
                            "尚未发现链接中的设备，请先扫描。",
                            "Scan to find the linked device.",
                        )
                        .into(),
                        None,
                    )
                }
            }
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
                .child(ui.caption(text).flex_1().min_w_0())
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
                .0
                .front()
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
            Action::Show(device) if self.guest.is_none() => {
                if let Some(Intent::Device(_)) = take(cx, id) {
                    self.follow_target(Target::Device(device), w, cx);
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
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[gpui::test]
    fn stale_or_dismissed_intents_never_read_a_provider(cx: &mut TestAppContext) {
        let (sender, receiver) = channel();
        let reads = Arc::new(AtomicUsize::new(0));
        let request = || {
            let reads = reads.clone();
            Intent::Share(Box::new(move || {
                reads.fetch_add(1, Ordering::SeqCst);
                None
            }))
        };
        assert!(!sender.send((0..9).map(|_| request()).collect()));
        assert!(sender.send(vec![request(), request()]));
        cx.update(|app| listen(app, &receiver));
        cx.run_until_parked();
        cx.update(|app| {
            let first = app.global::<Pending>().0[0].0;
            let second = app.global::<Pending>().0[1].0;
            assert!(take(app, second).is_none());
            drop(take(app, first));
            assert!(take(app, first).is_none());
            assert_eq!(reads.load(Ordering::SeqCst), 0);
            let Some(Intent::Share(copy)) = take(app, second) else {
                panic!()
            };
            copy();
            assert_eq!(reads.load(Ordering::SeqCst), 1);
            assert!(take(app, second).is_none());
        });
        drop(sender);
        cx.run_until_parked();
    }
}
