//! The guest holds the plugin set lock. Resolve on a separate worker so Core
//! can recheck the live instance and grants without reentering that lock.
use super::{ActionApproval, CallError, Effect, ReviewAction, State, content};
use crate::live::Event;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use synra_core::plugin_events::ActionOutcome;

pub(in crate::live) struct Granted {
    ticket: ActionApproval,
    action: ReviewAction,
    text: Arc<str>,
    apply: Box<dyn FnOnce(&str) -> bool + Send>,
    deadline: Instant,
}

impl State {
    pub(super) fn queue_granted(
        &self,
        ticket: ActionApproval,
        action: ReviewAction,
        text: &str,
    ) -> Result<String, CallError> {
        let (text, mut origin) = content::validate(action, text)
            .ok_or_else(|| CallError::new(CallError::BAD_ARGUMENT, "invalid action content"))?;
        let Some(Effect::Apply(apply)) = self
            .approval
            .handlers
            .lock()
            .get(action)
            .and_then(|adapter| adapter.bind(&text, &mut origin))
        else {
            return Err(CallError::new("unavailable", "no current target"));
        };
        let id = ticket.id();
        // Never replay an old keystroke after an unrelated system call stalls.
        let deadline = Instant::now() + Duration::from_secs(2);
        self.granted
            .try_send(Granted {
                ticket,
                action,
                text,
                apply,
                deadline,
            })
            .map_err(|_| CallError::new("busy", "system action queue busy"))?;
        Ok(serde_json::json!({"approval":id}).to_string())
    }
}

pub(in crate::live) fn run(state: &State, jobs: async_channel::Receiver<Granted>) {
    while let Ok(job) = jobs.recv_blocking() {
        if state.stop.is_cancelled() {
            break;
        }
        let outcome = job.ticket.resolve(true, |bound| {
            bound == job.action
                && !state.stop.is_cancelled()
                && Instant::now() < job.deadline
                && (job.apply)(&job.text)
        });
        if matches!(outcome, Ok(ActionOutcome::Completed)) {
            state.report(match job.action {
                ReviewAction::WriteClipboard => Event::ClipboardWritten,
                ReviewAction::OpenUrl => Event::UrlDispatched,
                ReviewAction::SimulateKeys => Event::ShortcutSent,
                _ => unreachable!("interactive actions never enter this queue"),
            });
        }
    }
}
