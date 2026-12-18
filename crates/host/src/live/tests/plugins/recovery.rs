use super::*;
use crate::diagnostics::Event;

fn interrupt(config: &HostConfig) -> Result<()> {
    for _ in 0..synra_observe::crash::SAFE_MODE_THRESHOLD {
        let mut owner = Profile::claim(config.clone())?.unwrap();
        let status = owner.begin_desktop();
        assert_eq!(owner.begin_desktop(), status);
        assert!(!status.plugins_paused());
    }
    Ok(())
}

#[test]
fn recovery_preserves_consent_and_requires_restart_to_run_guests() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "recovery");
    let host = Host::start(config.clone())?;
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    let fresh = install(&host, &package)?;
    host.manage_plugin(Consent(fresh.key, vec![]))?;
    host.manage_plugin(Enable(card(&host, |p| p.approved).key))?;
    let running = card(&host, |p| p.active);
    host.shutdown(LIMIT)?;

    interrupt(&config)?;
    let mut owner = Profile::claim(config.clone())?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    assert!(owner.finish_desktop().is_err());
    safe.scan()?;
    assert!(
        safe.diagnostics()
            .after(0)
            .iter()
            .any(|entry| entry.event == Event::SafeMode)
    );
    let paused = card(&safe, |_| true);
    assert_eq!(running.key, paused.key);
    assert!(paused.enabled && paused.approved && !paused.active && paused.failure.is_none());
    assert!(safe.manage_plugin(Review(package.clone())).is_err());
    assert!(safe.snapshot().plugins.review.is_none());
    assert_eq!(owner.acknowledge_exit()?, Recovery::ResumeOnRestart);
    assert!(safe.manage_plugin(Review(package)).is_err());
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    assert_eq!(owner.begin_desktop(), Recovery::Clean);
    let resumed = owner.start()?;
    assert_eq!(card(&resumed, |p| p.active).key, running.key);
    resumed.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    drop(owner);

    interrupt(&config)?;
    let mut owner = Profile::claim(config)?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    let paused = card(&safe, |_| true);
    safe.manage_plugin(Disable(paused.key))?;
    let disabled = card(&safe, |p| !p.enabled);
    assert!(safe.manage_plugin(Enable(disabled.key.clone())).is_err());
    assert!(
        safe.manage_plugin(Consent(disabled.key.clone(), vec![]))
            .is_err()
    );
    safe.manage_plugin(Revoke(disabled.key))?;
    safe.manage_plugin(Remove(card(&safe, |p| !p.approved).key))?;
    wait(&safe, |s| s.plugins.installed.is_empty());
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    Ok(())
}

#[test]
fn publisher_keys_are_visible_but_read_only_during_safe_mode() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "safe-keys");
    let host = Host::start(config.clone())?;
    let package = crate::signed_fixture(dir.path(), ID, &[], false)?;
    let signer = install(&host, &package)?.signer.unwrap();
    host.shutdown(LIMIT)?;
    interrupt(&config)?;
    let mut owner = Profile::claim(config)?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::SafeMode);
    let safe = owner.start()?;
    let snapshot = wait(&safe, |s| s.plugins.ready);
    assert_eq!(&snapshot.plugins.publishers[0], &signer);
    assert!(
        safe.manage_plugin(Publisher(
            snapshot.plugins.publisher_request,
            signer,
            crate::KeyDecision::Trusted
        ))
        .is_err()
    );
    let after = wait(&safe, |s| s.plugins.revision > snapshot.plugins.revision);
    assert_eq!(
        after.plugins.publishers[0].decision,
        crate::KeyDecision::Seen
    );
    safe.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    Ok(())
}
