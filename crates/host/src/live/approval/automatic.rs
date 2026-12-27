//! A guest can still be executing when it requests a system action. Resolve
//! on a separate worker so Core can recheck the live instance and grants.
use super::{ActionApproval, CallError, Effect, ReviewAction, State, content};
use crate::live::{Event, diagnostics::SelectionIssue};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use synra_core::plugin_events::ActionOutcome;
use synra_protocol::PluginId;

pub(in crate::live) struct Granted {
    pub(super) ticket: ActionApproval,
    pub(super) action: ReviewAction,
    pub(super) text: Arc<str>,
    pub(super) effect: Effect,
    pub(super) plugin: PluginId,
    pub(super) deadline: Instant,
}

impl State {
    pub(super) fn direct_selection(&self, plugin: &PluginId, revision: i64) -> bool {
        self.action_grant(plugin, revision, "platform:share-selection")
    }

    pub(super) fn action_grant(&self, plugin: &PluginId, revision: i64, name: &str) -> bool {
        self.db
            .lock()
            .plugin_ui_snapshot(plugin.as_str())
            .ok()
            .flatten()
            .is_some_and(|auth| {
                auth.authority.permits_ui()
                    && auth.authority.revision == revision
                    && auth
                        .grants
                        .iter()
                        .any(|grant| grant.granted && grant.capability == name)
            })
    }

    pub(super) fn queue_granted(
        &self,
        plugin: &PluginId,
        ticket: ActionApproval,
        action: ReviewAction,
        text: &str,
    ) -> Result<String, CallError> {
        let (text, mut origin) = content::validate(action, text)
            .ok_or_else(|| CallError::new(CallError::BAD_ARGUMENT, "invalid action content"))?;
        let paste = action == ReviewAction::WriteClipboard
            && self.action_grant(plugin, ticket.revision(), "platform:paste-clipboard");
        let copy = action == ReviewAction::ReadSelection
            && self.action_grant(plugin, ticket.revision(), "platform:simulate-keys");
        let effect = {
            let handlers = self.approval.handlers.lock();
            if paste {
                handlers.bind_paste()
            } else {
                handlers
                    .get(action)
                    .and_then(|adapter| adapter.bind_direct(&text, &mut origin, copy))
            }
        };
        let effect = effect.ok_or_else(|| {
            if action == ReviewAction::ReadSelection {
                self.report(Event::SelectionFailed(SelectionIssue::Focus));
            }
            CallError::new("unavailable", "no current target")
        })?;
        let id = ticket.id();
        // Never replay an old keystroke after an unrelated system call stalls.
        let deadline = Instant::now() + Duration::from_secs(2);
        self.granted
            .try_send(Granted {
                ticket,
                action,
                text,
                effect,
                plugin: plugin.clone(),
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
        let apply = match job.effect {
            Effect::Preview(read) if job.action == ReviewAction::ReadSelection => {
                let authorized = || state.direct_selection(&job.plugin, job.ticket.revision());
                if Instant::now() >= job.deadline
                    || job.ticket.check_selection().is_err()
                    || !authorized()
                {
                    let _ = job.ticket.resolve(false, |_| false);
                    continue;
                }
                let value = read();
                if state.stop.is_cancelled() || !authorized() {
                    let _ = job.ticket.resolve(false, |_| false);
                    continue;
                }
                if let Some(value) = value
                    .as_deref()
                    .filter(|text| content::clipboard_text(text))
                {
                    if matches!(
                        job.ticket.share_selection(value),
                        Ok(ActionOutcome::Completed)
                    ) {
                        state.report(Event::SelectionApproved);
                    }
                } else {
                    let issue = match value {
                        Some(text) if text.len() > 1024 => SelectionIssue::TooLong,
                        Some(text) if !text.trim().is_empty() => SelectionIssue::Invalid,
                        _ => SelectionIssue::Unreadable,
                    };
                    state.report(Event::SelectionFailed(issue));
                    let _ = job.ticket.resolve(true, |_| false);
                }
                continue;
            }
            Effect::Paste(paste) if job.action == ReviewAction::WriteClipboard => {
                let outcome = job.ticket.resolve_paste(|| {
                    if state.stop.is_cancelled() || Instant::now() >= job.deadline {
                        ActionOutcome::Failed
                    } else {
                        paste(&job.text)
                    }
                });
                if matches!(
                    outcome,
                    Ok(ActionOutcome::PasteSent | ActionOutcome::ClipboardOnly)
                ) {
                    state.report(Event::ClipboardWritten);
                }
                continue;
            }
            Effect::Apply(apply) => apply,
            _ => continue,
        };
        let outcome = job.ticket.resolve(true, |bound| {
            bound == job.action
                && !state.stop.is_cancelled()
                && Instant::now() < job.deadline
                && apply(&job.text)
        });
        if matches!(outcome, Ok(ActionOutcome::Completed)) {
            state.report(match job.action {
                ReviewAction::WriteClipboard => Event::ClipboardWritten,
                ReviewAction::OpenUrl => Event::UrlDispatched,
                ReviewAction::SimulateKeys => Event::ShortcutSent,
                ReviewAction::SendSelection => continue,
                _ => unreachable!("interactive actions never enter this queue"),
            });
        }
    }
}
