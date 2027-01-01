//! A surface-only platform keeps the management route alive under the guest.
//! The child retains its own session, editor handles, focus scope and subscription.
use super::*;
use gpui::{AppContext, Global};

/// A launcher with a single native surface cannot open secondary windows.
pub struct SingleWindow;
impl Global for SingleWindow {}

/// Native text-only clipboard hooks. Permissions remain bound to the active page.
#[derive(Clone)]
pub struct ClipboardService(pub std::sync::Arc<dyn Fn(&PluginPage) + Send + Sync>);
impl Global for ClipboardService {}

/// Raw contacts stay with the platform view and its foreground-only connection.
#[derive(Clone)]
pub struct TouchService(pub std::sync::Arc<dyn Fn(synra_host::GestureOffer) + Send + Sync>);
impl Global for TouchService {}

impl Workspace {
    pub(crate) fn embed_guest(
        &mut self,
        ticket: Rc<Reservation>,
        page: PluginPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = self.source.clone();
        let child = cx.new(|cx| Self::guest_page(source, ticket, page, window, cx));
        if child.read(cx).guest_binding().is_none() {
            self.focus_page(window, cx);
            cx.notify();
            return;
        }
        cx.observe_in(&child, window, |parent, child, window, cx| {
            if child.read(cx).guest.is_none() && parent.embedded.as_ref() == Some(&child) {
                parent.embedded = None;
                parent.focus_page(window, cx);
                cx.notify();
            }
        })
        .detach();
        self.embedded = Some(child);
        cx.notify();
    }
}
