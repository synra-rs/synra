//! Only explicit navigation enumerates saved files. Closing the panel drops
//! its foreground task, so a late lookup cannot open Explorer after dismissal.
use super::*;
use crate::workspace::Page;
use gpui::Window;
use synra_host::{RequestId, SavedFile};

#[cfg(all(test, feature = "smoke"))]
mod tests;

#[derive(Default)]
pub(crate) struct Inbox {
    pub files: Vec<SavedFile>,
    pub more: bool,
    pub latest: Option<RequestId>,
    pub cursors: Vec<RequestId>,
    pub error: Option<Failure>,
    task: Option<Task<()>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Failure {
    Listing,
    Missing,
}

#[derive(Clone, Copy)]
pub(crate) enum Browse {
    First,
    Previous,
    Next,
}

impl Inbox {
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
}

impl Workspace {
    pub(crate) fn latest_saved(&self) -> Option<RequestId> {
        self.live
            .snapshot
            .as_ref()?
            .transfers
            .iter()
            .find(|t| !t.is_plugin() && t.status == synra_host::TransferState::Received)
            .map(|t| t.id)
    }

    pub(crate) fn close_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live.inbox = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(crate) fn browse_inbox(
        &mut self,
        action: Browse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let allowed = if let Some(guest) = &self.guest {
            guest.active
                && !guest.picking
                && self.plugins.choosing.is_none()
                && self.plugins.file.is_none()
                && self.guest_binding().is_some_and(|(snapshot, card, _)| {
                    let Some(host) = slot.get() else { return false };
                    let current = host.snapshot();
                    card.navigation.inbox.is_some()
                        && current.epoch == snapshot.epoch
                        && current.plugins.revision == snapshot.plugins.revision
                })
        } else {
            self.page == Page::Home
        };
        if !allowed || self.live.hidden || self.live.inbox.as_ref().is_some_and(Inbox::busy) {
            return;
        }
        let before = match action {
            Browse::First => None,
            Browse::Next => {
                let Some(last) = self
                    .live
                    .inbox
                    .as_ref()
                    .filter(|i| i.more)
                    .and_then(|i| i.files.last())
                else {
                    return;
                };
                Some(last.id)
            }
            Browse::Previous => {
                let Some(inbox) = self.live.inbox.as_ref().filter(|i| !i.cursors.is_empty()) else {
                    return;
                };
                inbox.cursors.iter().rev().nth(1).copied()
            }
        };
        if self.live.incoming.is_none() {
            self.focus_page(window, cx);
        }
        let latest = self.latest_saved();
        let slot = slot.clone();
        let read = cx
            .background_executor()
            .spawn(async move { slot.get()?.saved_file_page(before).ok() });
        let inbox = self.live.inbox.get_or_insert_default();
        inbox.latest = latest;
        inbox.error = None;
        inbox.task = Some(cx.spawn(async move |weak, cx| {
            let page = read.await;
            let _ = weak.update(cx, |this, cx| {
                let Some(inbox) = this.live.inbox.as_mut() else {
                    return;
                };
                inbox.task = None;
                if let Some((files, more)) = page {
                    match action {
                        Browse::First => inbox.cursors.clear(),
                        Browse::Next => inbox.cursors.extend(before),
                        Browse::Previous => {
                            inbox.cursors.pop();
                        }
                    }
                    inbox.files = files;
                    inbox.more = more;
                } else {
                    inbox.error = Some(Failure::Listing);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn reveal_saved(
        &mut self,
        id: RequestId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        self.focus_page(window, cx);
        let Some(inbox) = self.live.inbox.as_mut().filter(|i| !i.busy()) else {
            return;
        };
        let Some(file) = inbox.files.iter().find(|file| file.id == id).cloned() else {
            return;
        };
        let slot = slot.clone();
        let read = cx
            .background_executor()
            .spawn(async move { slot.get()?.saved_file_location(&file).ok() });
        inbox.error = None;
        inbox.task = Some(cx.spawn(async move |weak, cx| {
            let path = read.await;
            let _ = weak.update(cx, |this, cx| {
                let Some(inbox) = this.live.inbox.as_mut() else {
                    return;
                };
                inbox.task = None;
                if let Some(path) = path {
                    cx.reveal_path(&path);
                } else {
                    inbox.error = Some(Failure::Missing);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
