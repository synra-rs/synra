mod sightings;

use std::{
    sync::Arc,
    thread::{Builder, JoinHandle},
    time::Duration,
};

use synra_core::{
    listener::{self, Incoming, IncomingRequest, PairingResult},
    supervisor::Cancellation,
    worker,
};
use synra_protocol::session::PlatformKind;
use synra_store::{Seen, sqlite::now_ms};

use super::{Event, State};

pub(super) fn platform(kind: PlatformKind) -> &'static str {
    match kind {
        PlatformKind::Android => "android",
        PlatformKind::Ios => "ios",
        _ => "desktop",
    }
}

pub(super) fn discover(state: Arc<State>) {
    let mut sightings = sightings::Sightings::default();
    let clock = state.clone();
    worker::run_recording(
        &state.discovery,
        &state.kernel,
        &state.scan.deadline,
        &state.stop,
        move || clock.discovery_tick(),
        |candidates| {
            let now = now_ms();
            let mut changed = false;
            for candidate in candidates {
                let row = Seen {
                    device_id: candidate.device_id.to_string(),
                    display_name: candidate.display_name.clone(),
                    platform: platform(candidate.platform.unwrap_or(PlatformKind::Desktop)).into(),
                    seen_at_ms: candidate.last_seen_ms,
                    source: candidate.address.to_string(),
                };
                let online = state
                    .kernel
                    .lock()
                    .recent_address(candidate.device_id, now)
                    .is_some();
                if online {
                    state.revocations.discovered(candidate.device_id);
                }
                if let Some(to_store) = sightings.observe(row, online) {
                    changed = true;
                    // Only a live announcement can create history. A delayed
                    // departure or shutdown flush must not undo removal.
                    let result = if online {
                        state.db.lock().record_seen_device(&to_store)
                    } else {
                        state.db.lock().flush_seen_device(&to_store)
                    };
                    if result.is_err() {
                        sightings.retry(&to_store);
                        state.report(Event::DiscoveryStore);
                    }
                }
            }
            if changed {
                state.invalidate();
            }
        },
    );
    let _ = state.discovery.lock().goodbye(now_ms());
    for row in sightings.pending() {
        if state.db.lock().flush_seen_device(&row).is_err() {
            state.report(Event::DiscoveryStore);
        }
    }
}

// The input receiver permits one live session. Pending file decisions also
// hold a socket. Reserve space for a short control exchange at full load.
const INPUT_SESSIONS: usize = 1;
const CONTROL_RESERVE: usize = 1;
const MAX_CONNECTIONS: usize = super::transfers::MAX_INCOMING + INPUT_SESSIONS + CONTROL_RESERVE;

struct Connection {
    stop: Cancellation,
    thread: JoinHandle<()>,
}

pub(super) fn listen(state: &Arc<State>, mut incoming: Incoming) {
    let mut clients: Vec<Connection> = Vec::new();
    loop {
        let stream = match incoming.accept(None) {
            Ok(Some(stream)) => stream,
            Ok(None) => break,
            Err(_) => {
                state.report(Event::Listener);
                if state.stop.wait(Duration::from_millis(200)) {
                    break;
                }
                continue;
            }
        };
        let mut index = 0;
        while index < clients.len() {
            if clients[index].thread.is_finished() {
                finish(clients.swap_remove(index), state);
            } else {
                index += 1;
            }
        }
        if clients.len() >= MAX_CONNECTIONS || state.stop.is_cancelled() {
            continue;
        }
        let handler = state.clone();
        let stop = Cancellation::new();
        let socket = stop.clone();
        let thread = Builder::new().name("synra-incoming".into()).spawn(move || {
            // Invalid or unrelated connections do not produce user prompts.
            let Ok(request) =
                listener::receive_request(&handler.kernel, stream, &handler.directory, &socket)
            else {
                return;
            };
            match request {
                IncomingRequest::Plugin(event) => {
                    if event.answer(&handler.events, now_ms()).is_err() {
                        handler.journal.record(Event::PluginReply);
                    }
                }
                IncomingRequest::Input => {}
                IncomingRequest::Push(channel) => {
                    if let Ok(file) = channel.receive(&handler.events) {
                        handler.receive(file, socket);
                    }
                }
                IncomingRequest::Transfer(file) => handler.receive(*file, socket),
                IncomingRequest::Pairing(PairingResult::Paired) => handler.report(Event::Paired),
                IncomingRequest::Pairing(PairingResult::Unpaired(peer)) => {
                    handler.end_relationship(peer, Event::Forgotten);
                }
                IncomingRequest::Pairing(PairingResult::Repaired(peer)) => {
                    handler.end_relationship(peer, Event::Paired);
                }
                IncomingRequest::Pairing(PairingResult::StoreFailed) => {
                    handler.report(Event::PairStore)
                }
                IncomingRequest::Pairing(PairingResult::ReplyFailed) => {
                    handler.report(Event::PairReply)
                }
                IncomingRequest::Pairing(PairingResult::NotPaired) => {}
            }
        });
        match thread {
            Ok(thread) => clients.push(Connection { stop, thread }),
            Err(_) => state.report(Event::WorkerStart),
        }
    }
    for client in &clients {
        client.stop.cancel();
    }
    for client in clients {
        finish(client, state);
    }
}

fn finish(client: Connection, state: &State) {
    if client.thread.join().is_err() {
        state.report(Event::WorkerExit);
    }
}
