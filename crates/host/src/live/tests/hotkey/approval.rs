//! Two installed guests exercise the reviewed route. Never acquire a system
//! window or send native input in this fixture.
use super::*;
use crate::ReviewAction::SimulateKeys;
use parking_lot::Mutex;

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn only_an_exact_local_review_can_deliver_once() -> Result<()> {
    exercise("sent")
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn decline_returns_a_terminal_status_without_sending() -> Result<()> {
    exercise("declined")
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn failed_handoff_is_never_reported_as_sent() -> Result<()> {
    exercise("failed")
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn lost_grant_discards_pending_shortcut() -> Result<()> {
    exercise("revoke")
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn forgotten_peer_cannot_use_an_existing_review() -> Result<()> {
    exercise("forget")
}

fn exercise(case: &'static str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    let writes = Arc::new(Mutex::new(Vec::new()));
    let captured = writes.clone();
    b.record_action(
        SimulateKeys,
        Arc::new(move |value| {
            captured.lock().push(value.to_owned());
            case == "sent"
        }),
    )?;
    let first = start(&a, false)?;
    let second = start(&b, true)?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(first))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "电脑首页确认")?;
    assert!(page.session().unwrap().activation(100).is_none());
    let snapshot = wait(&b, |s| s.approval.is_some());
    let prompt = snapshot.approval.as_ref().unwrap();
    assert_eq!(prompt.action, SimulateKeys);
    assert_eq!(prompt.peer, a.snapshot().local_id);
    let review = b.review_action(prompt.id)?;
    assert_eq!(review.text.as_ref(), "Ctrl+C");
    let mut wrong = review.clone();
    wrong.origin = Some("other".into());
    assert!(b.approve_action(wrong).is_err());
    let mut wrong = review.clone();
    wrong.text = "Ctrl+V".into();
    assert!(b.approve_action(wrong).is_err());
    assert!(writes.lock().is_empty());
    let expected = match case {
        "forget" | "revoke" => {
            if case == "forget" {
                b.forget_test_peer(prompt.peer)?;
            } else {
                b.manage_plugin(Revoke(second))?;
            }
            wait(&b, |s| s.approval.is_none());
            assert!(b.approve_action(review).is_err());
            assert!(writes.lock().is_empty());
            return Ok(());
        }
        "declined" => {
            b.decline_action(prompt.id)?;
            "已拒绝"
        }
        "failed" => {
            assert!(b.approve_action(review.clone()).is_err());
            "执行失败"
        }
        _ => {
            b.approve_action(review.clone())?;
            "按键已发送"
        }
    };
    result(&mut page, &changes, 200, expected)?;
    assert!(b.approve_action(review).is_err());
    if case == "declined" {
        assert!(writes.lock().is_empty());
    } else {
        assert_eq!(*writes.lock(), ["Ctrl+C"]);
    }
    Ok(())
}
