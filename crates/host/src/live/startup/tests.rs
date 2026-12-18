use super::*;
use std::{
    cell::Cell,
    net::{SocketAddr, TcpListener, UdpSocket},
    sync::mpsc::{Sender, channel},
};

// Only affect this test's synchronous startup, not other parallel profiles.
thread_local! {
    static INTERRUPT: Cell<Option<Sender<(SocketAddr, SocketAddr)>>> = const { Cell::new(None) };
}

pub(super) fn before_last_worker(tcp: SocketAddr, running: &Running) -> Result<()> {
    if let Some(report) = INTERRUPT.take() {
        let udp = running.state.discovery.lock().responder_address()?;
        report.send((tcp, udp))?;
        anyhow::bail!("injected late startup failure");
    }
    Ok(())
}

#[test]
fn late_start_failure_releases_workers_sockets_and_profile_before_returning() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = HostConfig {
        directory: dir.path().into(),
        network: Network::Loopback,
        display_name: None,
    };
    let (report, endpoints) = channel();
    INTERRUPT.set(Some(report));
    let error = Host::start(config.clone())
        .err()
        .context("expected failure")?;
    assert_eq!(error.to_string(), "injected late startup failure");

    let (tcp, udp) = endpoints.try_recv()?;
    assert!(tcp.ip().is_loopback() && udp.ip().is_loopback());
    let _listener = TcpListener::bind(tcp)?;
    let _responder = UdpSocket::bind(udp)?;
    let host = Host::start(config)?;
    host.shutdown(Duration::from_secs(5))?;
    host.shutdown(Duration::ZERO)?;
    dir.close()?;
    Ok(())
}
