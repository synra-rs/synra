use super::*;
use crate::{HostConfig, Network, Profile};

#[test]
fn incomplete_child() -> Result<()> {
    let Some(path) = std::env::var_os("SYNRA_TEST_INTERRUPTED_PROFILE") else {
        return Ok(());
    };
    let mut owner = Profile::claim(HostConfig {
        directory: path.into(),
        network: Network::Loopback,
        display_name: None,
    })?
    .unwrap();
    assert_ne!(owner.begin_desktop(), Recovery::Unavailable);
    // Bypass destructors. Only the OS releases the profile lock.
    std::process::exit(23)
}

#[test]
fn repeated_process_loss_latches_until_acknowledged() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for _ in 0..SAFE_MODE_THRESHOLD {
        let exit = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "live::recovery::tests::incomplete_child"])
            .env("SYNRA_TEST_INTERRUPTED_PROFILE", dir.path())
            .output()?;
        assert_eq!(exit.status.code(), Some(23));
    }
    let session = Session::begin(dir.path());
    assert_eq!(session.status(), Recovery::SafeMode);
    session.finish()?;
    let mut session = Session::begin(dir.path());
    assert_eq!(session.status(), Recovery::SafeMode);
    assert_eq!(session.acknowledge()?, Recovery::ResumeOnRestart);
    assert!(session.status().plugins_paused());
    assert!(session.acknowledge().is_err());
    session.finish()?;
    assert_eq!(Session::begin(dir.path()).status(), Recovery::Clean);
    Ok(())
}

#[test]
fn acknowledgement_only_clears_earlier_runs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let prior = Session::begin(dir.path());
    assert_eq!(prior.status(), Recovery::Clean);
    let mut session = Session::begin(dir.path());
    let pending = Recovery::Interrupted { count: 1 };
    assert_eq!(session.status(), pending);
    session.finish()?;
    session = Session::begin(dir.path());
    assert_eq!(session.status(), pending);
    let original = session.directory.clone();
    session.directory = original.join("missing");
    assert!(session.acknowledge().is_err());
    assert_eq!(session.status(), pending);
    session.directory = original;
    assert_eq!(session.acknowledge()?, Recovery::Clean);
    assert_eq!(Session::begin(dir.path()).status(), pending);
    Ok(())
}

#[test]
fn stale_or_future_starts_do_not_trigger_the_loop_guard() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut data = Record::read(&dir.path().join(MARKER))?;
    let step = i64::try_from(RECENT_WINDOW.as_millis())? + 1;
    for index in 1..=50 {
        assert!(!data.start(index * step).plugins_paused());
    }
    assert!(!data.start(0).plugins_paused());
    assert_eq!(data.interrupted.len(), MAX_REPORTS);
    data.save(dir.path())?;
    assert_eq!(
        Record::read(&dir.path().join(MARKER))?.interrupted.len(),
        MAX_REPORTS
    );
    Ok(())
}

#[test]
fn unexpected_data_is_left_intact_and_prevents_activation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(MARKER);
    for input in [
        "?".into(),
        " ".repeat(1025),
        r#"{"version":2,"active":null,"interrupted":[],"safe":false}"#.into(),
        r#"{"version":1,"active":null,"interrupted":[],"safe":false,"payload":"private"}"#.into(),
    ] {
        fs::write(&path, &input)?;
        let mut session = Session::begin(dir.path());
        assert_eq!(session.status(), Recovery::Unavailable);
        assert!(session.status().plugins_paused());
        assert!(session.acknowledge().is_err());
        session.finish()?;
        assert_eq!(fs::read_to_string(&path)?, input);
    }
    Ok(())
}
