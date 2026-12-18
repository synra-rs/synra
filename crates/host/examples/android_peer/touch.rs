//! Explicit opt-in for a disposable Touchpad receiver with no OS input.
use anyhow::{Context, Result, ensure};
use std::sync::mpsc::Receiver;
use synra_host::{Host, PluginAction, PointerAction, PointerEvent};

const ID: &str = "@synra-plugin/touchpad";

pub(super) fn handle(
    host: &Host,
    commands: &[&str],
    events: &Receiver<PointerEvent>,
) -> Result<()> {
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
    match commands {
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
            "touch [install ID | grant | enable | revoke | allow ID | deny ID | stop ID]"
        ),
    }
    Ok(())
}
