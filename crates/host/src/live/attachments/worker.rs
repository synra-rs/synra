//! Bounded worker for hashing, dialing and sending a single user-selected file.
use std::{
    cell::Cell,
    fs::File,
    sync::atomic::Ordering,
    time::{Duration, Instant, SystemTime},
};
use synra_core::{
    SendOptions, SessionError, TransferSender, dial_peer, reading_millis, send_prepared,
    transfer::{TransferFailure, TransferOutcome},
};
use synra_protocol::TraceId;
use synra_store::sqlite::now_ms;

use super::{Job, State};

impl Job {
    pub(super) fn run(
        &self,
        state: &State,
        file: File,
        name: &str,
        modified: SystemTime,
        reply: Option<synra_core::PeerLink>,
    ) {
        let outcome = match self.send(state, file, name, modified, reply) {
            Ok(()) => TransferOutcome::Completed,
            Err(outcome) => outcome,
        };
        self.progress.lock().finish(outcome, now_ms().max(0) as u64);
        state.views.transfer(&self.binding.key);
    }

    fn send(
        &self,
        state: &State,
        file: File,
        name: &str,
        modified: SystemTime,
        reply: Option<synra_core::PeerLink>,
    ) -> Result<(), TransferOutcome> {
        use TransferFailure::*;
        use TransferOutcome::{Cancelled, Failed};
        let binding = &self.binding;
        let check = || {
            if self.cancel.load(Ordering::Acquire) || state.stop.is_cancelled() {
                return Err(Cancelled);
            }
            if !binding.online(state) {
                return Err(Failed(Connection));
            }
            if !binding.current(state) {
                return Err(Failed(Authorization));
            }
            Ok(())
        };
        check()?;
        if file.metadata().and_then(|meta| meta.modified()).ok() != Some(modified) {
            return Err(Failed(FileIo));
        }
        // Validate the bound endpoint throughout hashing, approval and transmission.
        // A changed address requires a new choice. Never redial on the user's behalf.
        let last = Cell::new(Instant::now());
        let stopped = Cell::new(None);
        let cancelled = || {
            if stopped.get().is_some() {
                return true;
            }
            if self.cancel.load(Ordering::Acquire) || state.stop.is_cancelled() {
                stopped.set(Some(Cancelled));
            } else if last.get().elapsed() >= Duration::from_millis(100) {
                last.set(Instant::now());
                stopped.set(check().err());
            }
            stopped.get().is_some()
        };
        let size = self.progress.lock().total().bytes;
        let mut sender =
            TransferSender::from_selection(file, name, size, binding.key.id.clone(), cancelled)
                .map_err(|_| stopped.get().unwrap_or(Failed(FileIo)))?;
        check()?;
        let mut link = if let Some(link) = reply {
            if link.peer() != binding.peer {
                return Err(Failed(Authorization));
            }
            link
        } else {
            let (config, mut flags) = state.kernel.lock().dialling_parts();
            flags.timeout = Some(Duration::from_secs(2));
            dial_peer(
                &config,
                flags,
                binding.address,
                binding.peer,
                reading_millis(now_ms()),
            )
            .map_err(|_| Failed(Connection))?
            .into_link()
            .open_file_push(&state.events)
            .map_err(|_| Failed(Authorization))?
        };
        check()?;
        let mut options = SendOptions::new(
            TraceId::new(),
            now_ms(),
            Instant::now() + Duration::from_secs(1800),
        );
        options.interactive_review = true;
        options.idle_timeout = Duration::from_secs(120);
        self.progress.lock().start();
        state.views.transfer(&binding.key);
        let mut next_progress = Instant::now() + Duration::from_millis(100);
        send_prepared(&mut link, &mut sender, options, cancelled, |confirmed| {
            self.progress.lock().acknowledge(confirmed);
            let now = Instant::now();
            if now >= next_progress {
                state.views.transfer(&binding.key);
                next_progress = now + Duration::from_millis(100);
            }
        })
        .map_err(|error| match error {
            SessionError::Cancelled => stopped.get().unwrap_or(Cancelled),
            _ => TransferOutcome::from(&error),
        })?;
        Ok(())
    }
}
