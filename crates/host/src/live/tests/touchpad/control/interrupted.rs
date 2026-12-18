//! Lose the controller process while the receiver has a held button.
//! Both profiles are temporary. Only the receiver's recorder sees input.
use super::*;
use std::process::{Child, Command as Process};

const PROFILE: &str = "SYNRA_TEST_DRAG_SENDER";
const PORT: &str = "SYNRA_TEST_DRAG_PORT";

struct Controller(Child);

impl Drop for Controller {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn run_controller(directory: std::path::PathBuf) -> Result<()> {
    let mut owner = Profile::claim(HostConfig {
        directory,
        network: Network::Loopback,
        display_name: Some("sender".into()),
    })?
    .unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::Clean);
    let host = owner.start()?;
    host.emulate_controller(true)?;
    let key = start(&host, &["device:list", "device:input", "device:send:*"])?;
    host.query_test_port(std::env::var(PORT)?.parse()?)?;
    wait(&host, |s| {
        s.devices
            .iter()
            .any(|row| row.paired && s.nearby.contains(&row.device_id))
    });
    let page = prepare_offer(&host, &key)?;
    let link = page.gesture_offer(4)?.connect()?;
    let deadline = Instant::now() + LIMIT;
    while link.renew() != PointerPhase::Active {
        assert!(Instant::now() < deadline, "no consent from receiver");
        std::thread::sleep(Duration::from_millis(8));
    }
    let pad = link.capture(AREA)?;
    hold(&pad)?;
    // Never voluntarily release the drag. Bound the loop if the parent dies.
    let deadline = Instant::now() + LIMIT;
    while Instant::now() < deadline {
        assert_eq!(link.renew(), PointerPhase::Active);
        std::thread::sleep(Duration::from_millis(16));
    }
    anyhow::bail!("parent did not terminate the controller")
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn controller_process_loss_releases_drag_and_marks_interruption() -> Result<()> {
    if let Some(profile) = std::env::var_os(PROFILE) {
        return run_controller(profile.into());
    }

    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let id = a.snapshot().local_id;
    a.shutdown(LIMIT)?;
    let config = profile(&dir, "sender");
    let events = b.record_pointer()?;
    start(&b, &["platform:control-pointer"])?;
    let port = b
        .running
        .lock()
        .as_ref()
        .unwrap()
        .state
        .discovery
        .lock()
        .responder_address()?
        .port();
    // The Rust harness omits the crate name from its exact test filter.
    let (_, module) = module_path!().split_once("::").unwrap();
    let test = format!("{module}::controller_process_loss_releases_drag_and_marks_interruption");
    let mut child = Controller(
        Process::new(std::env::current_exe()?)
            .args(["--exact", &test, "--ignored", "--nocapture"])
            .env(PROFILE, &config.directory)
            .env(PORT, port.to_string())
            .spawn()?,
    );
    let deadline = Instant::now() + LIMIT * 6;
    while b.snapshot().pointer.is_none() {
        assert!(
            child.0.try_wait()?.is_none(),
            "controller exited before requesting input"
        );
        assert!(Instant::now() < deadline, "no input request");
        std::thread::sleep(Duration::from_millis(10));
    }
    let session = wait_phase(&b, PointerPhase::Pending);
    b.pointer(PointerAction::Accept(session))?;
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Created);
    expect_hold(&events)?;
    assert_eq!(wait_phase(&b, PointerPhase::Active), session);
    assert!(Profile::claim(config.clone())?.is_none());
    assert!(events.try_recv().is_err());
    let lost = Instant::now();
    child.0.kill()?;
    assert!(!child.0.wait()?.success());
    assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Released);
    println!("receiver released after {:?}", lost.elapsed());
    assert_eq!(wait_phase(&b, PointerPhase::Ended), session);
    assert!(b.pointer(PointerAction::Accept(session)).is_err());

    let mut owner = Profile::claim(config)?.unwrap();
    assert_eq!(owner.begin_desktop(), Recovery::Interrupted { count: 1 });
    let restarted = owner.start()?;
    assert_eq!(restarted.snapshot().local_id, id);
    discover(&restarted, &b)?;
    assert!(restarted.snapshot().pointer.is_none());
    assert_eq!(owner.acknowledge_exit()?, Recovery::Clean);
    assert_eq!(wait_phase(&b, PointerPhase::Ended), session);
    restarted.shutdown(LIMIT)?;
    owner.finish_desktop()?;
    b.shutdown(LIMIT)?;
    assert!(events.try_recv().is_err());
    Ok(())
}
