//! Keep both loopback sockets open but stop delivering bytes while a real
//! gesture is held. Neither endpoint gets to rely on TCP EOF for cleanup.
use super::*;
use async_io::Async;
use smol::future::race;
use std::{
    net::{Ipv4Addr, TcpListener, TcpStream},
    thread,
};

type Socket = Async<TcpStream>;

fn interruptible_link(a: &Host, b: &Host) -> Result<impl FnOnce() -> Result<(Socket, Socket)>> {
    let port = a.test_port(b.snapshot().local_id)?;
    let listener = Async::<TcpListener>::bind((Ipv4Addr::LOCALHOST, 0))?;
    let state = a.running.lock().as_ref().unwrap().state.clone();
    let simulation = state.simulation.as_ref().unwrap();
    *simulation.input_port.lock() = Some(listener.get_ref().local_addr()?.port());

    let (cut, freeze) = async_channel::bounded(1);
    let worker = thread::spawn(move || {
        block_on(race(
            async {
                let (phone, _) = listener.accept().await?;
                let desk = Socket::connect((Ipv4Addr::LOCALHOST, port)).await?;
                phone.get_ref().set_nodelay(true)?;
                desk.get_ref().set_nodelay(true)?;
                race(
                    async {
                        race(smol::io::copy(&phone, &desk), smol::io::copy(&desk, &phone)).await?;
                        anyhow::bail!("unexpected EOF before simulated interruption")
                    },
                    async {
                        freeze.recv().await?;
                        Ok::<_, anyhow::Error>(())
                    },
                )
                .await?;
                Ok((phone, desk))
            },
            async {
                smol::Timer::after(LIMIT * 2).await;
                anyhow::bail!("timed out waiting for the active drag")
            },
        ))
    });
    Ok(move || {
        *state.simulation.as_ref().unwrap().input_port.lock() = None;
        cut.send_blocking(())?;
        worker.join().unwrap()
    })
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn a_stalled_connection_releases_the_drag_without_an_explicit_close() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let (key, events) = sender(&a, &b)?;
    let page = propose(&a, &b, &key)?;
    let freeze = interruptible_link(&a, &b)?;
    let (link, pad) = accepted(&page, &b, &events)?;
    drag(&pad, &events)?;
    let sockets = freeze()?;
    let lost = Instant::now();
    pad.input(245_000, AREA, Change::Move, &[Contact { x: 60., ..POINT }])
        .unwrap();
    pad.tick(246_000).unwrap();
    dispatch(&pad)?;
    // The phone is still visible. Keep renewing until the sender itself
    // detects missing execution feedback, independent of the UI lease.
    let mut released = None;
    let mut ended = None;
    while released.is_none() || ended.is_none() {
        assert!(
            lost.elapsed() < LIMIT,
            "release={released:?} sender={ended:?}"
        );
        if ended.is_none() && link.renew() == PointerPhase::Ended {
            ended = Some(lost.elapsed());
        }
        if let Ok(event) = events.recv_timeout(Duration::from_millis(40)) {
            assert_eq!(event, PointerEvent::Released);
            assert!(released.replace(lost.elapsed()).is_none());
        }
    }
    // At least one write was held back, not just a quiet foreground.
    assert_eq!(sockets.0.get_ref().peek(&mut [0])?, 1);
    wait_phase(&b, PointerPhase::Ended);
    let snapshot = b.snapshot();
    let reason = snapshot
        .pointer
        .as_ref()
        .unwrap()
        .reason
        .as_deref()
        .unwrap();
    assert!(reason.contains("lease expired"), "{reason}");
    assert_eq!(pad.tick(270_000), Err(Reason::Closed));
    assert!(events.try_recv().is_err());
    println!(
        "silent sockets: sender ended after {:?}, receiver released after {:?}",
        ended.unwrap(),
        released.unwrap()
    );
    drop(sockets);
    // The old panel cannot resume the session or bypass another user decision.
    assert!(page.gesture_offer(4).is_err());
    drop(page);
    let next = propose(&a, &b, &key)?;
    let (new_link, id) = connect(&next, &b)?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    b.pointer(PointerAction::Stop(id))?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    wait_phase(&b, PointerPhase::Ended);
    drop(new_link);
    assert!(events.try_recv().is_err());
    Ok(())
}
