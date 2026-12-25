use super::super::plugins::{card, install};
use super::*;
use crate::{PluginAction::*, plugin_fixture};
use synra_core::SessionError;
use synra_protocol::session::TransferAbortReason::*;

pub(super) fn hosts(dir: &tempfile::TempDir) -> Result<(Host, Host)> {
    let (a, b) = super::super::hosts(dir)?;
    let cap = "file:transfer:receive";
    let package = plugin_fixture(dir.path(), "@acme/files", "1.0.0", &[cap])?;
    let fresh = install(&b, &package)?;
    b.manage_plugin(Consent(fresh.key, vec![cap.into()]))?;
    b.manage_plugin(Enable(card(&b, |p| p.approved).key))?;
    card(&b, |p| p.active);
    Ok((a, b))
}

#[test]
fn revoking_the_destination_interrupts_an_approved_transfer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let file = dir.path().join("partial.txt");
    fs::write(&file, "not committed")?;
    let (_link, id) = unfinished(&a, &b, &file)?;
    b.manage_plugin(Revoke(card(&b, |p| p.active).key))?;
    until(&b, id, Cancelled);
    assert!(files(&dir.path().join("receiver/plugin-files")).is_empty());
    Ok(())
}

#[test]
fn missing_or_disabled_destination_never_prompts_or_creates_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = super::super::hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let file = dir.path().join("notes.txt");
    fs::write(&file, "no fallback")?;
    for expected in [PluginMissing, PluginUnavailable] {
        let err = a.send_loopback_fixture(peer, &file).unwrap_err();
        assert!(
            matches!(err.downcast_ref::<SessionError>(), Some(SessionError::Aborted{reason}) if *reason == expected),
            "{err:#}"
        );
        assert!(b.snapshot().transfers.is_empty());
        assert!(!dir.path().join("receiver/plugin-files").exists());
        if expected == PluginMissing {
            let path = plugin_fixture(
                dir.path(),
                "@acme/files",
                "1.0.0",
                &["file:transfer:receive"],
            )?;
            install(&b, &path)?;
        }
    }
    Ok(())
}
