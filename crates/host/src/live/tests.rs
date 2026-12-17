use super::*;
use crate::{DeviceId, Pairing, PairingAction::*};
use std::{fs, time::Instant};

const LIMIT: Duration = Duration::from_secs(5);

fn profile(dir: &tempfile::TempDir, name: &str) -> HostConfig {
    HostConfig {
        directory: dir.path().join(name),
        network: Network::Loopback,
        display_name: Some(name.to_owned()),
    }
}

fn wait(host: &Host, predicate: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let updates = host.subscribe();
    smol::block_on(smol::future::race(
        async {
            loop {
                let snapshot = updates.recv().await.expect("host closed");
                if predicate(&snapshot) {
                    return snapshot;
                }
            }
        },
        async {
            smol::Timer::after(LIMIT).await;
            panic!(
                "timed out waiting for update, last state {:?}",
                host.snapshot()
            )
        },
    ))
}

fn discover(a: &Host, b: &Host) -> Result<()> {
    a.discover_local(b)?;
    let (a_id, b_id) = (a.snapshot().local_id, b.snapshot().local_id);
    wait(a, |s| {
        s.nearby.contains(&b_id) && s.devices.iter().any(|row| row.device_id == b_id)
    });
    wait(b, |s| s.nearby.contains(&a_id));
    Ok(())
}

fn prompt(a: &Host, b: &Host) -> Result<(crate::RequestId, crate::RequestId)> {
    a.pairing(Start(b.snapshot().local_id))?;
    let offer = wait(a, |s| matches!(s.pairing, Some(Pairing::Outgoing(_))));
    let ask = wait(b, |s| matches!(s.pairing, Some(Pairing::Incoming(_))));
    let Some(Pairing::Outgoing(out)) = &offer.pairing else {
        unreachable!()
    };
    let Some(Pairing::Incoming(incoming)) = &ask.pairing else {
        unreachable!()
    };
    assert_eq!(incoming.code, out.code);
    assert_eq!(incoming.peer, a.snapshot().local_id);
    assert_eq!(out.peer, b.snapshot().local_id);
    assert_ne!(incoming.id, out.id);
    Ok((out.id, incoming.id))
}

fn paired(id: DeviceId) -> impl Fn(&Snapshot) -> bool {
    move |s| {
        s.pairing.is_none()
            && s.devices
                .iter()
                .any(|row| row.device_id == id && row.paired)
    }
}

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
fn two_windowless_hosts_discover_pair_restart_and_forget() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = profile(&dir, "Office");
    let a = Host::start(first.clone())?;
    let b = Host::start(profile(&dir, "Phone"))?;
    let initial = a.snapshot();
    assert!(
        Host::start(first.clone()).is_err(),
        "a profile has a single writer"
    );
    let slow = a.subscribe();
    discover(&a, &b)?;
    let (out, incoming) = prompt(&a, &b)?;
    assert!(a.pairing(Accept(out)).is_err());
    assert!(b.pairing(Accept(out)).is_err());
    b.pairing(Accept(incoming))?;
    assert!(b.pairing(Accept(incoming)).is_err());
    let peer = b.snapshot().local_id;
    wait(&a, paired(peer));
    wait(&b, paired(initial.local_id));
    for host in [&a, &b] {
        let live = host.running.lock();
        let kernel = live.as_ref().unwrap().state.kernel.lock();
        assert!(
            kernel.sessions().is_empty(),
            "pairing must not retain a business session"
        );
    }
    assert!(a.pairing(Start(peer)).is_err());
    assert_eq!(slow.len(), 1);
    let latest = slow.try_recv()?;
    assert!(latest.revision > initial.revision);
    assert!(paired(peer)(&latest));
    a.shutdown(LIMIT)?;
    a.shutdown(LIMIT)?;
    assert!(slow.is_closed());
    assert!(a.scan().is_err());
    let restarted = Host::start(first)?;
    let restored = restarted.snapshot();
    assert_eq!(restored.local_id, initial.local_id);
    assert_ne!(restored.epoch, initial.epoch);
    assert!(restored.nearby.is_empty());
    assert!(paired(peer)(&restored));
    restarted.pairing(Forget(peer))?;
    wait(&restarted, |s| !paired(peer)(s));
    assert!(
        restarted.pairing(Start(peer)).is_err(),
        "stored IP is not a live route"
    );
    Ok(())
}

#[test]
fn rejection_and_blocking_do_not_grant_trust() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "sender"))?;
    let b = Host::start(profile(&dir, "receiver"))?;
    discover(&a, &b)?;
    let (_, id) = prompt(&a, &b)?;
    b.pairing(Decline(id))?;
    wait(&a, |s| s.notice.as_deref() == Some("对方拒绝了配对"));
    let (_, next) = prompt(&a, &b)?;
    assert!(b.pairing(Accept(id)).is_err());
    b.pairing(Block(next))?;
    let peer = a.snapshot().local_id;
    wait(&b, |s| {
        s.devices
            .iter()
            .any(|d| d.device_id == peer && d.blocked && !d.paired)
    });
    assert!(b.pairing(Start(peer)).is_err());
    assert!(b.pairing(Forget(peer)).is_err());
    b.pairing(Unblock(peer))?;
    wait(&b, |s| s.devices.iter().all(|d| !d.blocked && !d.paired));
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
