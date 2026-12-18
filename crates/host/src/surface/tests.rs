use super::*;
use std::sync::mpsc;
use std::time::Duration;

const AREA: Geometry = Geometry {
    width: 1080,
    height: 1920,
    scale: 2.0,
};

fn p(id: u32, x: f64) -> Contact {
    Contact { id, x, y: 20.0 }
}

fn start() -> (Capture, Reader) {
    Capture::new(AREA, 2, |_| {}).unwrap()
}

fn read(reader: &mut Reader) -> Vec<Sample> {
    reader.try_batch().unwrap().current().unwrap().to_vec()
}

#[test]
fn final_position_precedes_release_even_before_a_display_tick() {
    let (mut cap, mut reader) = start();
    cap.input(0, AREA, Change::Down(1), &[p(1, 0.)]).unwrap();
    cap.input(100, AREA, Change::Move, &[p(1, 4.)]).unwrap();
    cap.input(200, AREA, Change::Move, &[p(1, 20.)]).unwrap();
    cap.input(300, AREA, Change::Up(1), &[p(1, 32.)]).unwrap();
    let batch = read(&mut reader);
    assert_eq!(batch.len(), 3);
    assert_eq!(batch[1].kind, Kind::FinalPosition);
    let [point] = batch[1].points.as_slice() else {
        panic!("missing final point")
    };
    assert_eq!((point.id, point.x, point.y), (1, 16., 10.));
    assert_eq!((batch[1].first_id, batch[1].id), (2, 4));
    assert_eq!(batch[2].kind, Kind::Up);
    assert!(batch[2].points.as_slice().is_empty());
    assert!(!cap.needs_frame());
    cap.tick(90000).unwrap();
    assert!(reader.try_batch().is_none());
}

#[test]
fn pending_motion_cannot_merge_across_a_new_contact() {
    let (mut cap, mut reader) = start();
    cap.input(0, AREA, Change::Down(1), &[p(1, 0.)]).unwrap();
    cap.input(1, AREA, Change::Move, &[p(1, 20.)]).unwrap();
    cap.input(2, AREA, Change::Down(2), &[p(2, 5.), p(1, 20.)])
        .unwrap();
    cap.input(3, AREA, Change::Up(1), &[p(1, 24.), p(2, 5.)])
        .unwrap();
    let rows = read(&mut reader);
    assert_eq!(rows[1].kind, Kind::Move);
    assert_eq!(rows[1].time_us, 1);
    assert_eq!(rows[1].points.as_slice().len(), 1);
    assert_eq!(rows[2].points.as_slice().len(), 2);
    assert_eq!(rows[4].points.as_slice()[0].id, 2);
}

#[test]
fn old_or_repeated_hold_replies_cannot_duplicate_the_timer() {
    let (mut cap, mut reader) = start();
    cap.input(0, AREA, Change::Down(1), &[p(1, 0.)]).unwrap();
    let id = read(&mut reader)[0].id;
    cap.tick(130000).unwrap();
    cap.arm(id, Some(120000));
    assert_eq!(cap.deadline(), Some(120000));
    cap.tick(130001).unwrap();
    let hold = read(&mut reader);
    assert_eq!(hold[0].kind, Kind::Hold);
    cap.arm(id, Some(145000));
    cap.arm(hold[0].id, Some(120000));
    assert_eq!(cap.deadline(), None);
    cap.tick(150000).unwrap();
    assert!(reader.try_batch().is_none());
    cap.input(151000, AREA, Change::Up(1), &[p(1, 0.)]).unwrap();
    cap.input(152000, AREA, Change::Down(1), &[p(1, 0.)])
        .unwrap();
    cap.arm(hold[0].id, Some(200000));
    assert_eq!(cap.deadline(), None);
}

#[test]
fn cadence_is_stable_and_a_stall_does_not_accumulate_slots() {
    for hz in [60, 90, 120, 144] {
        let (mut cap, mut reader) = start();
        cap.input(0, AREA, Change::Down(7), &[p(7, 0.)]).unwrap();
        read(&mut reader);
        let mut count = 0;
        let mut last = 1;
        for i in 1..=hz {
            let at = i * 1_000_000 / hz;
            cap.input(at, AREA, Change::Move, &[p(7, i as f64)])
                .unwrap();
            cap.tick(at).unwrap();
            if let Some(batch) = reader.try_batch() {
                let [sample] = batch.current().unwrap() else {
                    panic!("catch-up burst")
                };
                assert_eq!(sample.first_id, last + 1);
                assert_eq!(sample.id, i + 1);
                last = sample.id;
                count += 1;
            }
        }
        assert_eq!(count, 60, "{hz} Hz");
        for i in 0..10 {
            cap.input(1500000 + i, AREA, Change::Move, &[p(7, 2.)])
                .unwrap();
            cap.tick(1500000 + i).unwrap();
        }
        assert_eq!(read(&mut reader).len(), 1);
    }
}

#[test]
fn overload_invalidates_queued_and_claimed_work_and_stops_once() {
    let (tx, rx) = mpsc::channel();
    let (mut cap, mut reader) = Capture::new(AREA, 2, move |why| tx.send(why).unwrap()).unwrap();
    cap.input(0, AREA, Change::Down(1), &[p(1, 1.)]).unwrap();
    let claimed = reader.try_batch().unwrap();
    for i in 1..=CAPACITY as u64 {
        let at = i * 20_000;
        cap.input(at, AREA, Change::Move, &[p(1, i as f64)])
            .unwrap();
        cap.tick(at).unwrap();
    }
    assert_eq!(
        cap.input(700000, AREA, Change::Up(1), &[p(1, 1.)]),
        Err(Reason::Overflow)
    );
    assert!(claimed.current().is_none());
    assert!(reader.try_batch().is_none());
    cap.handle().stop(Reason::Cancelled);
    drop(reader);
    drop(cap);
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Reason::Overflow]);
}

#[test]
fn stop_wakes_an_idle_reader_and_never_crosses_sessions() {
    let (cap, mut reader) = start();
    let (other, _other_reader) = start();
    let stop = cap.handle();
    smol::block_on(smol::future::race(
        async {
            let receive = reader.next_batch();
            futures_lite::pin!(receive);
            assert!(smol::future::poll_once(&mut receive).await.is_none());
            stop.stop(Reason::GuestFailed);
            assert!(receive.await.is_none());
        },
        async {
            smol::Timer::after(Duration::from_secs(1)).await;
            panic!("reader stuck")
        },
    ));
    assert!(!cap.handle().active());
    assert!(other.handle().active());
}

#[test]
fn malformed_events_and_geometry_changes_are_terminal() {
    let rotated = Geometry {
        height: AREA.width,
        width: AREA.height,
        ..AREA
    };
    for (at, area, change, points, reason) in [
        (9, AREA, Change::Move, vec![p(1, 1.)], Reason::ClockReversed),
        (
            10,
            rotated,
            Change::Move,
            vec![p(1, 1.)],
            Reason::GeometryChanged,
        ),
        (
            10,
            AREA,
            Change::Move,
            vec![p(1, f64::NAN)],
            Reason::InvalidContacts,
        ),
        (
            10,
            AREA,
            Change::Move,
            vec![p(2, 1.)],
            Reason::InvalidContacts,
        ),
        (
            10,
            AREA,
            Change::Down(2),
            vec![p(1, 1.), p(1, 1.)],
            Reason::InvalidContacts,
        ),
        (
            10,
            AREA,
            Change::Down(3),
            vec![p(1, 1.), p(2, 1.), p(3, 1.)],
            Reason::InvalidContacts,
        ),
    ] {
        let (mut cap, mut reader) = start();
        cap.input(10, AREA, Change::Down(1), &[p(1, 1.)]).unwrap();
        assert_eq!(cap.input(at, area, change, &points), Err(reason));
        assert!(reader.try_batch().is_none());
        assert_eq!(cap.tick(20), Err(Reason::Closed));
    }
}

#[test]
fn release_across_a_batch_boundary_keeps_the_same_capture() {
    let (mut cap, mut reader) = start();
    cap.input(0, AREA, Change::Down(1), &[p(1, 0.)]).unwrap();
    for i in 1..=6 {
        let time = i * 20_000;
        cap.input(time, AREA, Change::Move, &[p(1, i as f64)])
            .unwrap();
        cap.tick(time).unwrap();
    }
    cap.input(121_000, AREA, Change::Up(1), &[p(1, 7.)])
        .unwrap();
    let first = reader.try_batch().unwrap().into_guest(7, 4, 1).unwrap();
    let second = reader.try_batch().unwrap().into_guest(7, 4, 1).unwrap();
    assert_eq!(first.samples().len(), MAX_BATCH);
    let final_point = first.samples().last().unwrap();
    assert_eq!(final_point.kind, Kind::FinalPosition);
    assert_eq!(first.surface().width, 540.);
    assert_eq!(first.surface().height, 960.);
    assert!(first.surface() == second.surface());
    let [up] = second.samples() else {
        panic!("expected one up")
    };
    assert_eq!(up.kind, Kind::Up);
    assert_eq!(up.id, final_point.id + 1);
    assert_eq!(up.time_us, final_point.time_us);
    assert!(up.points.as_slice().is_empty());
}

#[test]
fn a_withdrawn_batch_cannot_be_prepared_for_wasm() {
    let (mut cap, mut reader) = start();
    cap.input(0, AREA, Change::Down(1), &[p(1, 0.)]).unwrap();
    let batch = reader.try_batch().unwrap();
    cap.handle().stop(Reason::Cancelled);
    assert_eq!(batch.into_guest(1, 2, 3), Err(Reason::Closed));
}
