use super::*;

#[test]
fn batched_ack_deducts_poll_age_and_counts_frames_not_ids() {
    let mut w = Window::default();
    for (first, id, at) in [(1, 4, 100), (5, 5, 200), (6, 8, 300)] {
        w.add(first, id, at, 320);
    }
    w.frame(4, 340);
    w.frame(8, 360);
    let receipt = json!({"first":4, "last":8, "ageUs": 100_000});
    w.ack(100_490, 100_510, &receipt);
    let report = w.report();
    assert_eq!(report["acks"], 1);
    assert_eq!(report["mergedSamples"], 5);
    assert_eq!(report["mergedFrames"], 1);
    assert_eq!(report["dispatchUs"]["max"], 220);
    assert_eq!(report["frameUs"]["p95"], 240);
    assert_eq!(report["ackUs"]["p50"], 200);
    assert_eq!(report["oldestAckUs"]["p50"], 400);
    assert_eq!(report["bracketMaxUs"], 20);
    assert_eq!(report["unackedFrames"], 0);
    assert_eq!(report["unmatched"], 0);
    w.ack(100_490, 100_510, &receipt);
    assert_eq!(w.report()["unmatched"], 1);
    assert_eq!(w.report()["acks"], 1);
}

#[test]
fn unknown_frames_and_inverted_ranges_never_fabricate_receipts() {
    let mut w = Window::default();
    w.add(1, 1, 100, 102);
    w.add(2, 2, 110, 111);
    w.frame(1, 120);
    w.frame(3, 125);
    for (first, last) in [(2, 1), (1, 2), (1, 3)] {
        w.ack(200, 202, &json!({"first":first,"last":last,"ageUs":1}));
    }
    let report = w.report();
    assert_eq!(report["unmatched"], 4);
    assert_eq!(report["unackedFrames"], 1);
    assert!(report["ackUs"].is_null());
}

#[test]
fn observations_have_a_hard_limit_and_do_not_recycle_old_ids() {
    let mut w = Window::default();
    for id in 1..=LIMIT as u64 + 1 {
        w.add(id, id, id, id);
        w.frame(id, id);
    }
    w.ack(2000, 2004, &json!({"first":1, "last":1,"ageUs":1000}));
    let report = w.report();
    assert_eq!(report["truncated"], true);
    assert_eq!(report["samples"], LIMIT);
    assert_eq!(report["frames"], LIMIT);
    assert_eq!(report["ackUs"]["max"], 1001);
    assert_eq!(report["unackedFrames"], LIMIT - 1);
    assert_eq!(distribution(1..=100)["p99"], 99);
}
