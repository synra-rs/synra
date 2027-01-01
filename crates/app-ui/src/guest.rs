//! Each native plugin window owns one verified foreground page. Nothing here
//! starts the host, schedules maintenance or consumes the main window's prompts.
mod inline;
pub use inline::{ClipboardService, SingleWindow, TouchService};
mod package;
mod registry;
#[cfg(feature = "smoke")]
mod timing;
#[cfg(feature = "smoke")]
pub(crate) use registry::only_guest;
pub(crate) use registry::{Reservation, track_closures};

use gpui::{Context, KeyDownEvent, Window};
use std::{rc::Rc, sync::Arc};
use synra_host::{PluginPage, Snapshot};

use crate::{Source, Workspace, workspace::Page};

pub(crate) struct Guest {
    ticket: Rc<Reservation>,
    pub active: bool,
    pub picking: bool,
    root_scroll: gpui::ScrollHandle,
    nested: std::cell::RefCell<std::collections::VecDeque<(u32, gpui::ScrollHandle)>>,
}

impl Guest {
    /// A guest can choose arbitrary node IDs. Bound the number of retained viewports.
    pub(crate) fn scroll(&self, back: Option<u32>) -> gpui::ScrollHandle {
        let Some(id) = back else {
            return self.root_scroll.clone();
        };
        let mut recent = self.nested.borrow_mut();
        let handle = recent
            .iter()
            .position(|(key, _)| *key == id)
            .and_then(|index| recent.remove(index))
            .map(|(_, scroll)| scroll)
            .unwrap_or_default();
        recent.push_front((id, handle.clone()));
        recent.truncate(12);
        handle
    }
}

#[cfg(feature = "smoke")]
impl Guest {
    pub(crate) fn timeline(&self) -> &Rc<timing::Timeline> {
        &self.ticket.timeline
    }
}

fn capturing() -> bool {
    cfg!(feature = "smoke") && std::env::var_os("SYNRA_SMOKE_DIR").is_some()
}

pub(crate) fn options(key: &synra_host::PluginKey, cx: &gpui::App) -> gpui::WindowOptions {
    let mut options = crate::settings(capturing(), cx);
    if let Some(bar) = &mut options.titlebar {
        bar.title = Some(format!("Synra · {}", key.id).into());
    }
    options
}

impl Workspace {
    pub(crate) fn new_guest(
        source: Source,
        ticket: Rc<Reservation>,
        page: PluginPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        ticket.bind(window);
        Self::guest_page(source, ticket, page, window, cx)
    }

    fn guest_page(
        source: Source,
        ticket: Rc<Reservation>,
        mut page: PluginPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut root = Self::shell(source, Page::Plugins, cx);
        root.guest = Some(Guest {
            ticket,
            active: true,
            picking: false,
            root_scroll: gpui::ScrollHandle::new(),
            nested: Default::default(),
        });
        root.focus_page(window, cx);
        root.observe_appearance(window, cx);
        if let Some(changes) = page.take_changes() {
            root.watch_surface(changes, cx);
        }
        root.plugins.editors.reconcile(Some(&page), cx);
        root.plugins.surface = Some(page);
        if let Source::Live(_, slot) = &root.source
            && let Some(host) = slot.get()
        {
            let updates = host.subscribe();
            root.live.snapshot = Some(host.snapshot());
            root.listen_guest(updates, cx);
        }
        cx.on_focus_lost(window, |view, window, cx| {
            // Never forward a removed button's next key to a neighbor.
            view.focus_page(window, cx);
        })
        .detach();
        cx.observe_window_activation(window, |view, window, cx| {
            view.guest_activity(
                window.is_window_active() && window.visibility().is_visible(),
                cx,
            );
        })
        .detach();
        cx.observe_window_visibility(window, |view, visibility, window, cx| {
            view.guest_activity(visibility.is_visible() && window.is_window_active(), cx);
        })
        .detach();
        if root.guest_binding().is_none() {
            root.retire_guest(cx);
        }
        root
    }

    pub(crate) fn guest_activity(&mut self, active: bool, cx: &mut Context<Self>) {
        let Some(guest) = &mut self.guest else { return };
        if guest.active == active {
            return;
        }
        guest.active = active;
        // A host-owned picker temporarily takes OS focus. Its activation
        // was already consumed and its result still needs explicit approval.
        if !guest.picking {
            if active {
                self.resume_surface(cx);
            } else {
                self.suspend_surface(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn guest_binding(
        &self,
    ) -> Option<(&Snapshot, &synra_host::PluginCard, &synra_host::ViewSession)> {
        let guest = self.guest.as_ref()?;
        let page = self.plugins.surface.as_ref()?;
        let snapshot = self.live.snapshot.as_deref()?;
        if guest.ticket.epoch != snapshot.epoch
            || guest.ticket.key != *page.key()
            || !snapshot.plugins.ready
        {
            return None;
        }
        let session = page.session()?;
        let card = snapshot.plugins.find_by_id(page.key().id.as_str())?;
        (card.key == *page.key() && card.active && card.has_view)
            .then_some((snapshot, card, session))
    }

    pub(crate) fn guest_snapshot(
        &mut self,
        snapshot: Arc<Snapshot>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(old) = self.live.snapshot.as_ref() else {
            return false;
        };
        if old.epoch != snapshot.epoch {
            return false;
        }
        if snapshot.revision <= old.revision {
            return true;
        }
        let devices_changed = old.devices_revision != snapshot.devices_revision;
        let catalog_changed = !Arc::ptr_eq(&old.plugins, &snapshot.plugins);
        let refresh_incoming = catalog_changed
            || snapshot.prompt() != old.prompt()
            || !snapshot.transfers.is_empty()
            || !old.transfers.is_empty();
        self.live.snapshot = Some(snapshot);
        if refresh_incoming {
            cx.notify();
        }
        if catalog_changed && self.guest_binding().is_none() {
            return false;
        }
        if (devices_changed || catalog_changed)
            && (self.plugins.file.is_some() || self.plugins.sync.is_some())
        {
            self.reconcile_reviews(cx);
            cx.notify();
        }
        true
    }

    pub(crate) fn retire_guest(&mut self, cx: &mut Context<Self>) {
        let Some(guest) = &self.guest else { return };
        self.plugins.clear_draft();
        if let Some(handle) = guest.ticket.window() {
            gpui::App::defer(cx, move |cx| {
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            });
        } else {
            self.guest = None;
            cx.notify();
        }
    }

    pub(crate) fn close_guest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .guest
            .as_ref()
            .is_some_and(|guest| guest.ticket.window().is_none())
        {
            self.retire_guest(cx);
            return;
        }
        self.plugins.clear_draft();
        window.remove_window();
        cx.notify();
    }

    pub(crate) fn guest_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.guest.as_ref().is_none_or(|guest| !guest.active)
            || self.plugins.editors.composing(window, cx)
        {
            return;
        }
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" if event.is_held => (),
            "escape" if self.plugins.choosing.is_some() => {
                self.focus_page(window, cx);
                self.cancel_sync(cx);
            }
            "escape" => {
                if let Some(file) = &self.plugins.file {
                    self.resolve_file(file.id, false, window, cx);
                } else if let Some(back) = self.guest_binding().and_then(|(_, _, session)| {
                    session.activation(session.view()?.navigation(true)?.0)
                }) {
                    self.activate_surface(&back, cx);
                } else if !self.plugins.busy() {
                    self.close_guest(window, cx);
                }
            }
            "home" | "end" | "pageup" | "pagedown"
                if key.modifiers == gpui::Modifiers::default()
                    && let Some(scroll) = self.plugins.outgoing_scroll() =>
            {
                crate::viewport::read_page(scroll, &key.key, window);
            }
            "tab" if key.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}
