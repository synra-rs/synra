mod interrupted;
mod load;
mod stalled;
mod traffic;

use super::*;
use crate::{
    GestureConnection, GesturePad, PluginPage, PointerAction, PointerEvent, PointerPhase,
    SessionId,
    surface::{Change, Contact, Geometry, Reason},
};
use std::sync::mpsc::Receiver;
use synra_core::input::Command;

const AREA: Geometry = Geometry {
    width: 720,
    height: 900,
    scale: 2.0,
};
const POINT: Contact = Contact {
    id: 2,
    x: 10.,
    y: 30.,
};

#[cfg(windows)]
pub(in crate::live::tests) fn remember_target(a: &Host, b: &Host) -> Result<PluginKey> {
    a.emulate_controller(true)?;
    let events = b.record_pointer()?;
    let key = start(
        a,
        &[
            "device:list",
            "device:input",
            "device:send:*",
            "storage:local:read",
            "storage:local:write",
        ],
    )?;
    start(b, &["platform:control-pointer"])?;
    let mut page = propose(a, b, &key)?;
    let (link, pad) = accepted(&page, b, &events)?;
    drag(&pad, &events)?;
    page.suspend();
    assert_eq!(link.renew(), PointerPhase::Ended);
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    wait_phase(b, PointerPhase::Ended);
    Ok(key)
}

fn sender(a: &Host, b: &Host) -> Result<(PluginKey, Receiver<PointerEvent>)> {
    a.emulate_controller(true)?;
    let events = b.record_pointer()?;
    let key = start(a, &["device:list", "device:input", "device:send:*"])?;
    start(b, &["platform:control-pointer"])?;
    discover(a, b)?;
    Ok((key, events))
}

fn propose(a: &Host, b: &Host, key: &PluginKey) -> Result<PluginPage> {
    discover(a, b)?;
    let page = prepare_offer(a, key)?;
    assert!(
        b.snapshot()
            .pointer
            .as_ref()
            .is_none_or(|p| p.phase == PointerPhase::Ended)
    );
    Ok(page)
}

fn prepare_offer(a: &Host, key: &PluginKey) -> Result<PluginPage> {
    let mut page = block_on(a.open_plugin_page(key.clone()))?;
    press(&mut page, 10)?;
    press(&mut page, 21)?;
    assert!(page.gesture_offer(21).is_err());
    assert!(page.gesture_offer(4).is_ok(), "{}", text(&page, 2));
    Ok(page)
}

fn wait_phase(b: &Host, phase: PointerPhase) -> SessionId {
    wait(b, |s| s.pointer.as_ref().is_some_and(|p| p.phase == phase))
        .pointer
        .as_ref()
        .unwrap()
        .session
}

fn connect(page: &PluginPage, b: &Host) -> Result<(GestureConnection, SessionId)> {
    let offer = page.gesture_offer(4)?;
    assert_eq!(offer.name(), "receiver");
    assert_eq!(offer.target(), b.snapshot().local_id);
    let duplicate = page.gesture_offer(4)?;
    let link = offer.connect()?;
    assert!(duplicate.connect().is_err());
    assert!(page.gesture_offer(4).is_err());
    let id = wait_phase(b, PointerPhase::Active);
    Ok((link, id))
}

fn activate(
    page: &PluginPage,
    b: &Host,
    events: &Receiver<PointerEvent>,
) -> Result<GestureConnection> {
    let (link, _) = connect(page, b)?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    let end = Instant::now() + LIMIT;
    while link.renew() != PointerPhase::Active {
        assert!(Instant::now() < end, "not active");
        std::thread::sleep(Duration::from_millis(8));
    }
    Ok(link)
}

fn accepted(
    page: &PluginPage,
    b: &Host,
    events: &Receiver<PointerEvent>,
) -> Result<(GestureConnection, GesturePad)> {
    let link = activate(page, b, events)?;
    let pad = link.capture(AREA)?;
    assert!(link.capture(AREA).is_err());
    Ok((link, pad))
}

fn dispatch(pad: &GesturePad) -> Result<()> {
    block_on(smol::future::race(pad.dispatch(), async {
        smol::Timer::after(LIMIT).await;
        anyhow::bail!("gesture dispatch stalled")
    }))
}

fn hold(pad: &GesturePad) -> Result<()> {
    for (at, change) in [
        (0, Change::Down(2)),
        (20_000, Change::Up(2)),
        (70_000, Change::Down(2)),
    ] {
        pad.input(at, AREA, change, &[POINT]).unwrap();
    }
    dispatch(pad)?;
    assert_eq!(pad.deadline(), Some(190_000));
    pad.tick(190_000).unwrap();
    dispatch(pad)?;
    assert_eq!(pad.deadline(), None);
    Ok(())
}

fn expect_hold(events: &Receiver<PointerEvent>) -> Result<()> {
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::LeftClick)
    );
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::LeftDown)
    );
    Ok(())
}

fn drag(pad: &GesturePad, events: &Receiver<PointerEvent>) -> Result<()> {
    hold(pad)?;
    expect_hold(events)?;
    pad.input(210_000, AREA, Change::Move, &[Contact { x: 42., ..POINT }])
        .unwrap();
    assert!(pad.needs_frame());
    pad.tick(211_000).unwrap();
    dispatch(pad)?;
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::Move { dx: 16., dy: 0. })
    );
    Ok(())
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn native_capture_to_real_wasm_to_tcp_drag_loses_authority_on_hide_and_revoke() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let (key, events) = sender(&a, &b)?;
    for revoke in [false, true] {
        let mut page = propose(&a, &b, &key)?;
        let (link, pad) = accepted(&page, &b, &events)?;
        drag(&pad, &events)?;
        if revoke {
            a.manage_plugin(Revoke(key.clone()))?;
            assert!(page.session().is_none());
        } else {
            page.suspend();
        }
        assert_eq!(link.renew(), PointerPhase::Ended);
        assert_eq!(pad.tick(230_000), Err(Reason::Closed));
        assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
        wait_phase(&b, PointerPhase::Ended);
        assert!(events.try_recv().is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn foreground_revocation_covers_pending_and_active_input_without_closing_the_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let (key, events) = sender(&a, &b)?;
    let page = propose(&a, &b, &key)?;
    let cancelled = page.gesture_offer(4)?;
    let worker = page.gesture_offer(4)?;
    cancelled.cancel();
    assert!(worker.connect().is_err());
    assert!(page.gesture_offer(4).is_err());
    assert!(b.snapshot().pointer.is_none());
    drop(page);

    let page = propose(&a, &b, &key)?;
    let pending = page.gesture_offer(4)?;
    let link = pending.connect()?;
    wait_phase(&b, PointerPhase::Active);
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    pending.cancel();
    assert_eq!(link.renew(), PointerPhase::Ended);
    wait_phase(&b, PointerPhase::Ended);
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    assert!(events.try_recv().is_err());
    drop(page);

    let page = propose(&a, &b, &key)?;
    let active = page.gesture_offer(4)?;
    let (link, pad) = accepted(&page, &b, &events)?;
    // Delayed lifecycle callbacks must not stop a later proposal.
    pending.cancel();
    cancelled.cancel();
    drag(&pad, &events)?;
    active.cancel();
    active.cancel();
    assert!(page.session().is_some());
    assert_eq!(link.renew(), PointerPhase::Ended);
    assert_eq!(pad.tick(230_000), Err(Reason::Closed));
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    wait_phase(&b, PointerPhase::Ended);
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn stale_offer_and_remote_stop_never_start_capture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let (key, events) = sender(&a, &b)?;
    let mut page = propose(&a, &b, &key)?;
    let stale = page.gesture_offer(4)?;
    press(&mut page, 22)?;
    assert!(stale.connect().is_err());
    assert!(b.snapshot().pointer.is_none());
    press(&mut page, 10)?;
    press(&mut page, 21)?;
    let (link, id) = connect(&page, &b)?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    b.pointer(PointerAction::Stop(id))?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    let end = Instant::now() + LIMIT;
    while link.renew() != PointerPhase::Ended {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(link.capture(AREA).is_err());
    assert!(events.try_recv().is_err());
    Ok(())
}
