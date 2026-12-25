//! Same gesture trace with an idle link and with an attachment on the same
//! two profiles. A slow recorder simulates work before execution ACKs.
use super::*;
use serde_json::Value;
use std::{sync::atomic::AtomicU64, thread};
use traffic::Traffic;

const MOVES: u64 = 120;
const DISPLAY_US: u64 = 16_667;

fn at(origin: Instant, target: u64) -> u64 {
    thread::sleep(Duration::from_micros(target).saturating_sub(origin.elapsed()));
    origin.elapsed().as_micros() as u64
}

fn receipts(link: &GestureConnection) -> Result<Value> {
    let deadline = Instant::now() + LIMIT;
    loop {
        assert_eq!(link.renew(), PointerPhase::Active);
        let stats: Value = serde_json::from_str(&link.timing_report().unwrap())?;
        assert_eq!(stats["truncated"], false);
        assert_eq!(stats["unmatched"], 0);
        if stats["unackedFrames"] == 0 {
            assert_eq!(
                stats["frames"].as_u64().unwrap(),
                stats["acks"].as_u64().unwrap() + stats["mergedFrames"].as_u64().unwrap()
            );
            return Ok(stats);
        }
        assert!(Instant::now() < deadline, "missing ACK: {stats}");
        thread::sleep(Duration::from_millis(15));
    }
}

fn run(
    mut page: PluginPage,
    b: &Host,
    events: &Receiver<PointerEvent>,
    traffic: Option<&Traffic>,
    delay: u64,
) -> Result<()> {
    let link = activate(&page, b, events)?;
    let clock = Instant::now();
    assert!(link.begin_timing(0));
    let pad = link.capture(AREA)?;
    for (offset, change) in [
        (0, Change::Down(2)),
        (20_000, Change::Up(2)),
        (70_000, Change::Down(2)),
    ] {
        pad.input(at(clock, offset), AREA, change, &[POINT])
            .unwrap();
        dispatch(&pad)?;
    }
    let hold = pad.deadline().context("drag did not arm")?;
    pad.tick(at(clock, hold)).unwrap();
    dispatch(&pad)?;
    for expected in [Command::LeftClick, Command::LeftDown] {
        assert_eq!(events.recv_timeout(LIMIT)?, PointerEvent::Applied(expected));
    }

    let start = clock.elapsed().as_micros() as u64;
    let mut progress = Vec::new();
    for i in 1..=MOVES {
        let time = at(clock, start + DISPLAY_US * i);
        let contact = Contact {
            x: POINT.x + (4 * i) as f64,
            ..POINT
        };
        pad.input(time, AREA, Change::Move, &[contact]).unwrap();
        pad.tick(time).unwrap();
        if !pad.needs_frame() {
            dispatch(&pad)?;
        }
        if i % 12 == 0 {
            assert_eq!(link.renew(), PointerPhase::Active);
            if let Some(traffic) = traffic {
                progress.push(traffic.confirmed());
            }
        }
    }
    if pad.needs_frame() {
        let next = clock.elapsed().as_micros() as u64 + DISPLAY_US;
        pad.tick(at(clock, next)).unwrap();
        dispatch(&pad)?;
    }
    if traffic.is_some() {
        assert!(
            progress.windows(2).all(|pair| pair[0] < pair[1]),
            "file stopped progressing during motion: {progress:?}"
        );
    }
    let stats = receipts(&link)?;
    let stop = Instant::now();
    page.suspend();
    let mut distance = 0.;
    let mut count = 0;
    loop {
        match events.recv_timeout(LIMIT)? {
            PointerEvent::Released => break,
            PointerEvent::Applied(Command::Move { dx, dy }) if dx > 0. && dy == 0. => {
                distance += dx;
                count += 1;
            }
            other => panic!("unexpected pointer action: {other:?}"),
        }
    }
    let release = stop.elapsed().as_micros();
    assert_eq!(distance, (MOVES * 2) as f64);
    assert_eq!(stats["acks"], count + 2);
    wait_phase(b, PointerPhase::Ended);
    assert_eq!(link.renew(), PointerPhase::Ended);
    assert!(events.try_recv().is_err());
    println!("delayMs={delay} progress={progress:?} releaseUs={release} {stats}");
    Ok(())
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn drag_and_release_survive_concurrent_attachment_and_slow_receipts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let delay = Arc::new(AtomicU64::new(0));
    let current = delay.clone();
    a.emulate_controller(true)?;
    let events = b.record_pointer_with_delay(move || {
        Duration::from_millis(current.load(Ordering::Acquire))
    })?;
    let key = start(&a, &["device:list", "device:input", "device:send:*"])?;
    start(&b, &["platform:control-pointer"])?;
    b.install_receiver_fixture(dir.path())?;
    for ms in [0, 40] {
        delay.store(ms, Ordering::Release);
        run(propose(&a, &b, &key)?, &b, &events, None, ms)?;
        let page = propose(&a, &b, &key)?;
        let traffic = Traffic::default();
        let path = dir.path().join(format!("concurrent-{ms}.bin"));
        traffic.during(&a, &b, &path, || run(page, &b, &events, Some(&traffic), ms))?;
        assert!(events.try_recv().is_err());
    }
    Ok(())
}
