//! A receipt must originate in a gesture in this visible session. Background
//! callbacks and action dispatches never contribute to a page's selection.
use super::{PluginPage, ReadTicket, Signal};
use std::{
    cell::Cell,
    sync::{Arc, Weak},
};
use synra_protocol::RequestId;

#[derive(Clone, Copy, Default)]
enum Probe {
    #[default]
    Inactive,
    Listening,
    Captured(RequestId),
}

thread_local! {
    // Wasmtime invokes the synchronous import on the caller's thread. There is
    // no await or hand-off to the status socket worker inside this scope.
    static PROBE: Cell<Probe> = const { Cell::new(Probe::Inactive) };
}

pub(in crate::live::plugins) fn record_probe(ticket: RequestId) {
    if !matches!(PROBE.get(), Probe::Inactive) {
        PROBE.set(Probe::Captured(ticket));
    }
}

pub(super) fn capture<T>(call: impl FnOnce() -> T) -> (T, Option<RequestId>) {
    PROBE.set(Probe::Listening);
    let result = call();
    let ticket = match PROBE.take() {
        Probe::Captured(ticket) => Some(ticket),
        _ => None,
    };
    (result, ticket)
}

/// Neither the guest nor a different window can recreate this publication.
pub(in crate::live) struct PageApproval {
    lease: Weak<Signal>,
    generation: u64,
    publication: Weak<()>,
}

impl PageApproval {
    pub(super) fn new(page: &PluginPage, ticket: &ReadTicket) -> Self {
        Self {
            lease: Arc::downgrade(&page.lease),
            generation: page.lease.generation(),
            publication: ticket.0.clone(),
        }
    }

    pub(in crate::live) fn current(&self) -> bool {
        self.publication.upgrade().is_some()
            && self
                .lease
                .upgrade()
                .is_some_and(|lease| lease.current(self.generation))
    }
}
