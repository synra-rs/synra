use super::*;
use crate::{PluginAction, PointerAction, PointerEvent, PointerPhase, PointerProbe, SessionId};
use synra_core::input::Command;

const ID: &str = "@synra-plugin/touchpad";
const CAP: &str = "platform:control-pointer";

fn session(host: &Host, phase: PointerPhase) -> SessionId {
    wait(host, |s| {
        s.pointer.as_ref().is_some_and(|p| p.phase == phase)
    })
    .pointer
    .as_ref()
    .unwrap()
    .session
}

fn until_status(probe: &PointerProbe, phase: &str) -> Result<()> {
    let end = Instant::now() + LIMIT;
    while probe.status()?["phase"] != phase {
        assert!(Instant::now() < end, "did not reach {phase}");
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn enable(b: &Host, dir: &tempfile::TempDir, grant: bool) -> Result<crate::PluginKey> {
    let package = crate::plugin_fixture(dir.path(), ID, "1.0.0", &[CAP])?;
    let installed = plugins::install(b, &package)?;
    let grants = if grant { vec![CAP.to_owned()] } else { vec![] };
    b.manage_plugin(PluginAction::Consent(installed.key, grants))?;
    let approved = plugins::card(b, |p| p.approved);
    b.manage_plugin(PluginAction::Enable(approved.key))?;
    Ok(plugins::card(b, |p| p.active).key)
}

#[test]
fn unknown_and_ungranted_requests_never_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let events = b.record_pointer()?;
    assert!(b.record_pointer().is_err());
    let _key = enable(&b, &dir, false)?;
    for plugin in ["@acme/unknown", ID] {
        let probe = a.probe_pointer(&b, plugin)?;
        until_status(&probe, "ended")?;
        assert!(b.snapshot().pointer.is_none());
        assert!(events.try_recv().is_err());
    }
    Ok(())
}

#[test]
fn only_matching_consent_starts_input_and_stop_releases_the_drag() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let events = b.record_pointer()?;
    let key = enable(&b, &dir, true)?;
    discover(&a, &b)?;
    let probe = a.probe_pointer(&b, ID)?;
    let first = session(&b, PointerPhase::Pending);
    assert!(events.try_recv().is_err());
    assert!(probe.frame(&[Command::LeftDown]).is_err());
    b.pointer(PointerAction::Decline(first))?;
    until_status(&probe, "ended")?;
    assert!(events.try_recv().is_err());
    assert!(b.pointer(PointerAction::Accept(first)).is_err());

    for revoke in [false, true] {
        let probe = a.probe_pointer(&b, ID)?;
        let id = session(&b, PointerPhase::Pending);
        assert_ne!(id, first);
        assert!(b.pointer(PointerAction::Accept(first)).is_err());
        assert!(events.try_recv().is_err());
        b.pointer(PointerAction::Accept(id))?;
        assert!(b.pointer(PointerAction::Accept(id)).is_err());
        until_status(&probe, "active")?;
        assert_eq!(session(&b, PointerPhase::Active), id);
        assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
        probe.frame(&[Command::LeftDown])?;
        assert_eq!(
            events.recv_timeout(LIMIT)?,
            PointerEvent::Applied(Command::LeftDown)
        );
        if revoke {
            b.manage_plugin(PluginAction::Revoke(key.clone()))?;
        } else {
            b.pointer(PointerAction::Stop(id))?;
        }
        assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
        assert_eq!(session(&b, PointerPhase::Ended), id);
        until_status(&probe, "ended")?;
        assert!(probe.frame(&[Command::LeftClick]).is_err());
        assert!(events.try_recv().is_err());
    }
    Ok(())
}

#[test]
fn forgetting_a_phone_ends_control_and_rejects_a_new_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let events = b.record_pointer()?;
    enable(&b, &dir, true)?;
    discover(&a, &b)?;
    let probe = a.probe_pointer(&b, ID)?;
    let id = session(&b, PointerPhase::Pending);
    b.pointer(PointerAction::Accept(id))?;
    until_status(&probe, "active")?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    b.forget_test_peer(a.snapshot().local_id)?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    assert_eq!(session(&b, PointerPhase::Ended), id);
    until_status(&a.probe_pointer(&b, ID)?, "ended")?;
    assert_eq!(session(&b, PointerPhase::Ended), id);
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
#[ignore = "requires SYNRA_TOUCHPAD_WASM from the Touchpad component build"]
fn cancelling_capture_releases_a_real_guest_drag_without_a_guest_up() -> Result<()> {
    use crate::surface::{Reason, replay::Guest};
    let mut guest = Guest::load();
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let events = b.record_pointer()?;
    enable(&b, &dir, true)?;
    discover(&a, &b)?;
    let probe = Arc::new(a.probe_pointer(&b, ID)?);
    let id = session(&b, PointerPhase::Pending);
    b.pointer(PointerAction::Accept(id))?;
    until_status(&probe, "active")?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);

    let (mut cap, _reader) = guest.hold_drag(probe.clone());
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::LeftClick)
    );
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::LeftDown)
    );
    cap.handle().stop(Reason::Cancelled);
    assert_eq!(cap.tick(200000), Err(Reason::Closed));
    assert!(probe.frame(&[Command::LeftClick]).is_err());
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    assert_eq!(session(&b, PointerPhase::Ended), id);
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
fn revoking_the_signing_key_stops_an_active_drag_and_releases_input() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let events = b.record_pointer()?;
    let package = crate::signed_fixture(dir.path(), ID, &[CAP], false)?;
    let installed = plugins::install(&b, &package)?;
    b.manage_plugin(PluginAction::Consent(installed.key, vec![CAP.into()]))?;
    let approved = plugins::card(&b, |p| p.approved);
    b.manage_plugin(PluginAction::Enable(approved.key))?;
    let active = plugins::card(&b, |p| p.active);
    discover(&a, &b)?;
    let probe = a.probe_pointer(&b, ID)?;
    let id = session(&b, PointerPhase::Pending);
    b.pointer(PointerAction::Accept(id))?;
    until_status(&probe, "active")?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    probe.frame(&[Command::LeftDown])?;
    assert_eq!(
        events.recv_timeout(LIMIT)?,
        PointerEvent::Applied(Command::LeftDown)
    );
    b.manage_plugin(PluginAction::Publisher(
        b.snapshot().plugins.publisher_request,
        active.signer.unwrap(),
        crate::KeyDecision::Revoked,
    ))?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    assert_eq!(session(&b, PointerPhase::Ended), id);
    until_status(&probe, "ended")?;
    assert!(probe.frame(&[Command::LeftClick]).is_err());
    Ok(())
}
