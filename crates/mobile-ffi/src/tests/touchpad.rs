//! UniFFI public methods on two isolated hosts. No real pointer output.
use super::*;
use std::time::Instant;
use synra_host::{PointerAction, PointerEvent, PointerPhase};

const LIMIT: Duration = Duration::from_secs(8);

fn wait_for(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + LIMIT;
    while !condition() {
        assert!(Instant::now() < end, "connection timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn bounds() -> TouchBounds {
    TouchBounds {
        width: 400,
        height: 300,
        scale: 2.,
    }
}

fn point() -> TouchPoint {
    TouchPoint {
        id: 7,
        x: 50.,
        y: 42.,
    }
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn current_panel_allows_one_capture_and_hide_interrupts_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = peers::hosts(&dir);
    a.host.emulate_controller(true).unwrap();
    let events = b.host.record_pointer().unwrap();
    let path = std::env::var_os("SYNRA_TOUCHPAD_PACKAGE").unwrap();
    let path = std::path::Path::new(&path);
    let id = "@synra-plugin/touchpad";
    let key = peers::install_with(&a, path, id, |p| {
        matches!(
            p.name.as_str(),
            "device:list" | "device:input" | "device:send:*"
        )
    });
    peers::install_with(&b, path, id, |p| p.name == "platform:control-pointer");
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    let token = panel.tree().unwrap().token;
    let choose = block_on(panel.dispatch(token, 10, None)).unwrap();
    let ask = block_on(panel.dispatch(choose.token.clone(), 21, None)).unwrap();
    assert!(panel.touch_offer(choose.token, 4).is_err());
    assert!(panel.touch_offer(ask.token.clone(), 22).is_err());
    let offer = panel.touch_offer(ask.token, 4).unwrap();
    assert_eq!(offer.target(), b.snapshot().local_id);
    assert_eq!(offer.name(), b.snapshot().local_name);
    assert!(b.host.snapshot().pointer.is_none());
    let link = offer.connect().unwrap();
    assert!(offer.connect().is_err());
    assert!(link.capture(bounds()).is_err());
    wait_for(|| {
        b.host
            .snapshot()
            .pointer
            .as_ref()
            .is_some_and(|p| p.phase == PointerPhase::Pending)
    });
    let session = b.host.snapshot().pointer.as_ref().unwrap().session;
    b.host.pointer(PointerAction::Accept(session)).unwrap();
    wait_for(|| link.renew() == TouchPhase::Active);
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), PointerEvent::Created);
    assert!(link.timing_report().is_none());
    let start = Instant::now();
    let now = || start.elapsed().as_micros() as u64;
    assert!(link.begin_timing(now()));
    assert!(!link.begin_timing(now()));
    let pad = link.capture(bounds()).unwrap();
    assert!(link.capture(bounds()).is_err());
    pad.input(now(), bounds(), TouchChange::Down { id: 7 }, point(), None)
        .unwrap();
    std::thread::sleep(Duration::from_millis(10));
    pad.input(now(), bounds(), TouchChange::Up { id: 7 }, point(), None)
        .unwrap();
    assert_eq!(block_on(pad.dispatch()).unwrap(), None);
    assert!(matches!(
        events.recv_timeout(LIMIT),
        Ok(PointerEvent::Applied(_))
    ));

    wait_for(|| {
        assert_eq!(link.renew(), TouchPhase::Active);
        link.timing_report().unwrap().contains("\"acks\":1")
    });
    block_on(smol::future::race(
        async {
            let read = async {
                assert!(pad.dispatch().await.is_err());
            };
            let hide = async {
                smol::Timer::after(Duration::from_millis(20)).await;
                panel.hide();
            };
            smol::future::zip(read, hide).await;
        },
        async {
            smol::Timer::after(LIMIT).await;
            panic!("reader still asleep after hiding");
        },
    ));
    assert_eq!(link.renew(), TouchPhase::Ended);
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), PointerEvent::Released);
    assert!(pad.tick(40_000).is_err());
    link.stop();
    let report = link.timing_report().unwrap();
    assert!(report.contains("\"frames\":1"));
    assert!(report.contains("\"samples\":3"));
    assert!(report.contains("\"unmatched\":0"));
    assert!(report.contains("\"unackedFrames\":0"));
    assert!(!report.contains(&offer.target()));
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
