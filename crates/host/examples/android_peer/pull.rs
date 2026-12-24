//! The Android client talks to a real loopback peer. Only the Explorer
//! selection is substituted, with the file explicitly picked at startup.
use anyhow::{Context, Result, ensure};
use synra_host::{Host, PluginAction};

const ID: &str = "@synra-plugin/synra";

pub(super) fn handle(host: &Host, commands: &[&str]) -> Result<()> {
    let snapshot = host.snapshot();
    let plugin = || {
        snapshot
            .plugins
            .installed
            .iter()
            .find(|p| p.key.id.as_str() == ID)
            .context("install Synra first")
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
                "check the Synra package and review token"
            );
            host.manage_plugin(PluginAction::InstallAndEnable(review.request))?;
        }
        ["send", id] => {
            let target = id.parse()?;
            host.test_port(target)?;
            let plan = host.plan_sync_to(plugin()?.key.clone(), target)?;
            println!("waiting for recipient {}", plan.target());
            plan.confirm()?;
        }
        ["revoke"] => host.manage_plugin(PluginAction::Revoke(plugin()?.key.clone()))?,
        _ => anyhow::bail!("synra install TOKEN | synra send DEVICE | synra revoke"),
    }
    Ok(())
}
