use std::{fs, time::Instant};

use synra_store::{DB_FILE_NAME, sqlite::now_ms};

use super::*;

#[test]
fn reservation_precedes_database_and_survives_host_shutdown() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "Desk");
    let mut lease = Profile::claim(config.clone())?.unwrap();
    assert!(Profile::claim(config.clone())?.is_none());
    assert!(!config.directory.join(DB_FILE_NAME).exists());
    let host = lease.start()?;
    assert!(lease.start().is_err());
    host.shutdown(LIMIT)?;
    assert!(Profile::claim(config.clone())?.is_none());
    drop(lease);
    assert!(Profile::claim(config)?.is_some());
    Ok(())
}

#[test]
fn cancellation_and_shutdown_clear_both_prompts_and_release_sockets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "one"))?;
    let b = Host::start(profile(&dir, "two"))?;
    discover(&a, &b)?;
    let (id, ask) = prompt(&a, &b)?;
    a.pairing(Cancel(id))?;
    wait(&b, |s| s.pairing.is_none());
    assert!(b.pairing(Accept(ask)).is_err());
    wait(&a, |s| s.pairing.is_none());
    let address = b
        .running
        .lock()
        .as_ref()
        .unwrap()
        .state
        .discovery
        .lock()
        .responder_address()?;
    let started = Instant::now();
    b.shutdown(LIMIT)?;
    assert!(started.elapsed() < LIMIT);
    std::net::UdpSocket::bind(address)?;
    Ok(())
}

#[test]
fn timed_out_worker_keeps_the_profile_until_a_successful_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut config = profile(&dir, "slow");
    config.display_name = None;
    let mut owner = Profile::claim(config.clone())?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::Clean);
    let host = owner.start()?;
    let (release, blocked) = std::sync::mpsc::channel::<()>();
    host.running
        .lock()
        .as_mut()
        .unwrap()
        .spawn("slow-test", move |_| {
            let _ = blocked.recv_timeout(LIMIT);
        })?;

    // The last worker cannot complete until explicitly released. No sleeps
    // or scheduler assumptions are needed to exercise the timeout.
    let error = host.shutdown(Duration::from_millis(10)).unwrap_err();
    assert!(error.to_string().contains("slow-test"), "{error}");
    assert!(owner.finish_desktop().is_err());
    assert!(Profile::claim(config.clone())?.is_none());
    let name = host.snapshot().local_name.clone();
    assert!(host.rename(&name, "Late change").is_err());

    release.send(())?;
    host.shutdown(LIMIT)?;
    host.shutdown(Duration::ZERO)?;
    owner.finish_desktop()?;
    drop(owner);
    let mut fresh = Profile::claim(config)?.unwrap();
    assert_eq!(fresh.begin_desktop(), Recovery::Clean);
    fresh.finish_desktop()
}

#[test]
fn never_migrate_an_unmarked_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "other");
    fs::create_dir(&config.directory)?;
    let db = config.directory.join(DB_FILE_NAME);
    fs::write(&db, b"old app")?;
    assert!(Host::start(config).is_err());
    assert_eq!(fs::read(db)?, b"old app");
    Ok(())
}

#[test]
fn closing_a_host_interrupts_unanswered_connections_and_releases_tcp() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "client"))?;
    let config = profile(&dir, "server");
    let b = Host::start(config.clone())?;
    discover(&a, &b)?;
    let endpoint = a
        .running
        .lock()
        .as_ref()
        .unwrap()
        .state
        .kernel
        .lock()
        .recent_address(b.snapshot().local_id, now_ms())
        .unwrap();
    let silent = std::net::TcpStream::connect_timeout(&endpoint, LIMIT)?;
    let _ = prompt(&a, &b)?;
    b.shutdown(Duration::from_secs(2))?;
    wait(&a, |s| {
        s.pairing.is_none() && !s.devices.iter().any(|d| d.paired)
    });
    drop(silent);
    let _bound = std::net::TcpListener::bind(endpoint)?;
    let fresh = Host::start(config)?;
    assert!(fresh.snapshot().pairing.is_none());
    assert!(!fresh.snapshot().devices.iter().any(|d| d.paired));
    Ok(())
}

#[test]
fn failed_start_releases_the_profile_and_never_starts_discovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let valid = profile(&dir, "valid");
    let mut invalid = valid.clone();
    invalid.display_name = Some("bad\nname".into());
    assert!(Host::start(invalid).is_err());
    let host = Host::start(valid)?;
    assert_eq!(host.snapshot().local_name, "valid");
    assert!(host.snapshot().devices.is_empty());
    Ok(())
}
