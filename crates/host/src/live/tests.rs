mod hotkey;
mod lifecycle;
mod name;
mod panel;
mod plugins;
mod pointer;
mod projection;
mod revocations;
mod starter;
#[cfg(windows)]
mod targets;
mod touchpad;
mod transfers;

use super::*;
use crate::{DeviceId, Pairing, PairingAction::*};
use std::sync::atomic::Ordering;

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

fn hosts(dir: &tempfile::TempDir) -> Result<(Host, Host)> {
    let a = Host::start(profile(dir, "sender"))?;
    let b = Host::start(profile(dir, "receiver"))?;
    discover(&a, &b)?;
    let (_, ask) = prompt(&a, &b)?;
    b.pairing(Accept(ask))?;
    wait(&a, paired(b.snapshot().local_id));
    wait(&b, paired(a.snapshot().local_id));
    Ok((a, b))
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
    restarted.forget_test_peer(peer)?;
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
    wait(&a, |s| s.notice == Some(Event::Refused));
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
    assert!(b.forget_test_peer(peer).is_err());
    b.remove_relationship(peer, "sender", DeviceChange::Unblock)?;
    wait(&b, |s| s.devices.iter().all(|d| !d.blocked && !d.paired));
    Ok(())
}

#[test]
fn failed_broadcasts_only_finish_the_matching_scan_and_allow_retry() -> Result<()> {
    let root = tempfile::tempdir()?;
    let host = Host::start(profile(&root, "scan-failure"))?;
    let state = host.running.lock().as_ref().unwrap().state.clone();
    host.scan()?;
    let first = state.scan.current().unwrap();
    host.scan()?;
    let second = state.scan.current().unwrap();
    state.finish_scan(first, true);
    assert_eq!(state.scan.current(), Some(second));
    state.finish_scan(second, true);
    wait(&host, |s| {
        s.scan.is_none() && s.notice == Some(Event::ScanFailed)
    });

    host.scan()?;
    let retry = state.scan.current().unwrap();
    state.finish_scan(retry, false);
    wait(&host, |s| {
        s.scan.is_none() && s.notice == Some(Event::ScanFinished)
    });

    host.scan()?;
    let last = state.scan.current().unwrap();
    state.report(Event::Paired);
    state.finish_scan(last, true);
    wait(&host, |s| {
        s.scan.is_none() && s.notice == Some(Event::Paired)
    });
    Ok(())
}

#[test]
fn only_the_visible_scan_can_be_cancelled_and_quiet_scans_finish() -> Result<()> {
    let root = tempfile::tempdir()?;
    let host = Host::start(profile(&root, "scan"))?;
    host.scan()?;
    let first = wait(&host, |s| s.scan.is_some()).scan.unwrap();
    host.scan()?;
    let second = wait(&host, |s| s.scan.is_some() && s.scan != Some(first))
        .scan
        .unwrap();
    assert!(host.cancel_scan(first).is_err());
    assert_eq!(host.snapshot().scan, Some(second));
    host.cancel_scan(second)?;
    wait(&host, |s| {
        s.scan.is_none() && s.notice == Some(Event::ScanCancelled)
    });
    assert!(host.cancel_scan(second).is_err());
    host.scan()?;
    wait(&host, |s| {
        s.scan.is_none() && s.notice == Some(Event::ScanFinished)
    });
    let other = Host::start(profile(&root, "after-scan"))?;
    discover(&host, &other)?;
    host.scan()?;
    wait(&host, |s| s.scan.is_some());
    host.shutdown(LIMIT)?;
    assert!(host.snapshot().scan.is_none());
    Ok(())
}
