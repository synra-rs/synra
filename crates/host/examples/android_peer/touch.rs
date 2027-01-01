//! Explicit opt-in for a disposable Touchpad receiver with no OS input.
use anyhow::{Context, Result, ensure};
#[path = "touch/assertions.rs"]
mod assertions;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc::Receiver,
};
use std::time::Duration;
use synra_host::PointerPhase;
use synra_host::{Host, PluginAction, PointerAction, PointerEvent};

const ID: &str = "@synra-plugin/touchpad";

pub(super) struct Recorder {
    delay: Arc<AtomicU64>,
    events: Receiver<PointerEvent>,
}

impl Recorder {
    pub(super) fn new(host: &Host) -> Result<Self> {
        let delay = Arc::new(AtomicU64::new(0));
        let value = delay.clone();
        let events = host.record_pointer_with_delay(move || {
            Duration::from_millis(value.load(Ordering::Relaxed))
        })?;
        Ok(Self { delay, events })
    }
}

pub(super) fn handle(host: &Host, commands: &[&str], recorder: &Recorder) -> Result<()> {
    let snapshot = host.snapshot();
    let key = || {
        snapshot
            .plugins
            .installed
            .iter()
            .find(|p| p.key.id.as_str() == ID)
            .map(|p| p.key.clone())
            .context("Touchpad is not installed")
    };
    let events = &recorder.events;
    match commands {
        ["send", peer] => {
            let target = peer.parse()?;
            host.test_port(target)?;
            let plan = host.plan_sync_to(key()?, target)?;
            println!("waiting for recipient {}", plan.target());
            plan.confirm()?;
        }
        ["delay", ms] => {
            let ms = ms.parse::<u64>()?;
            ensure!(ms <= 100, "delay must be 0..100 ms");
            recorder.delay.store(ms, Ordering::Relaxed);
            println!("Next recording will wait {ms} ms per command");
        }
        [
            "check",
            trace @ ("multi" | "clicks" | "third" | "palm" | "motion"),
        ] => {
            ensure!(
                snapshot
                    .pointer
                    .as_ref()
                    .is_some_and(|p| p.phase == PointerPhase::Ended),
                "wait for release"
            );
            let log: Vec<_> = events.try_iter().collect();
            assertions::check(trace, &log)?;
            println!(
                "verified {trace} with {} commands and one release",
                log.len() - 2
            );
        }
        ["install", token] => {
            let review = snapshot
                .plugins
                .review
                .as_ref()
                .context("use local-review")?;
            ensure!(
                review.id.as_str() == ID && review.request.to_string() == *token,
                "check local package ID and request"
            );
            host.manage_plugin(PluginAction::Install(review.request))?;
        }
        ["grant"] => host.manage_plugin(PluginAction::Consent(
            key()?,
            vec!["platform:control-pointer".into()],
        ))?,
        ["enable"] => host.manage_plugin(PluginAction::Enable(key()?))?,
        ["revoke"] => host.manage_plugin(PluginAction::Revoke(key()?))?,
        ["allow" | "deny" | "stop", token] => {
            let p = snapshot.pointer.as_ref().context("no request")?;
            ensure!(
                p.session.to_string() == *token && p.plugin_id.as_str() == ID,
                "check pointer session"
            );
            host.pointer(match commands[0] {
                "allow" => PointerAction::Accept(p.session),
                "deny" => PointerAction::Decline(p.session),
                _ => PointerAction::Stop(p.session),
            })?;
        }
        [] => {
            if let Some(p) = &snapshot.pointer {
                println!("pointer {} {:?} from {}", p.session, p.phase, p.peer);
            }
            for event in events.try_iter() {
                println!("{event:?}");
            }
        }
        _ => anyhow::bail!(
            "touch [send DEVICE | delay MS | check TRACE | install ID | grant | enable | revoke | allow ID | deny ID | stop ID]"
        ),
    }
    Ok(())
}
