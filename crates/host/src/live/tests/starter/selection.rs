//! A local fixture substitutes only the Windows accessibility provider.
use super::*;
use crate::ReviewAction::ReadSelection;
use std::sync::atomic::{AtomicUsize, Ordering};

const SAMPLE: &str = "private sample · 核对";

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn selection_requires_preview_then_shares_only_the_same_text() -> Result<()> {
    exercise("share")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn decline_before_preview_never_queries_the_provider() -> Result<()> {
    exercise("decline")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn invalid_preview_is_not_shared() -> Result<()> {
    exercise("invalid")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn revoke_after_preview_invalidates_the_review() -> Result<()> {
    exercise("revoke")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn decline_during_read_discards_late_selection() -> Result<()> {
    exercise("cancel")
}

fn exercise(case: &'static str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let count = Arc::new(AtomicUsize::new(0));
    let reads = count.clone();
    let (entered, started) = std::sync::mpsc::sync_channel(1);
    let (release, resumed) = std::sync::mpsc::sync_channel(1);
    let resumed = parking_lot::Mutex::new(resumed);
    b.record_selection(Arc::new(move || {
        reads.fetch_add(1, Ordering::Relaxed);
        if case == "cancel" {
            entered.send(()).unwrap();
            resumed.lock().recv_timeout(LIMIT).unwrap();
        }
        Some(if case == "invalid" { "a\nb" } else { SAMPLE }.to_owned())
    }))?;
    let sender = start(&a, true)?;
    let receiver = start_with(&b, true, &[ReadSelection])?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(sender))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 24)?;
    press(&mut page, 35)?;
    let prompt = wait(&b, |s| s.approval.is_some()).approval.clone().unwrap();
    let id = prompt.id;
    assert_eq!(prompt.action, ReadSelection);
    assert_eq!(count.load(Ordering::Relaxed), 0);
    assert!(!text(&page, 21).contains(SAMPLE));
    let status = match case {
        "decline" => {
            b.decline_action(id)?;
            "拒绝"
        }
        "cancel" => {
            std::thread::scope(|scope| {
                let read = scope.spawn(|| b.review_action(id));
                started.recv_timeout(LIMIT).unwrap();
                b.decline_action(id).unwrap();
                release.send(()).unwrap();
                assert!(read.join().unwrap().is_err());
            });
            "拒绝"
        }
        "invalid" => {
            assert!(b.review_action(id).is_err());
            "无法读取选区"
        }
        _ => {
            let review = b.review_action(id)?;
            assert_eq!(review.text.as_ref(), SAMPLE);
            assert_eq!(review.origin.as_deref(), Some("Sample editor"));
            assert!(!format!("{:?}", b.snapshot()).contains(SAMPLE));
            assert!(!format!("{:?}", b.diagnostics().after(0)).contains(SAMPLE));
            assert!(!text(&page, 21).contains(SAMPLE));
            let mut forged = review.clone();
            forged.text = "replacement".into();
            assert!(b.approve_action(forged).is_err());
            let repeated = b.review_action(id)?;
            assert!(Arc::ptr_eq(&repeated.text, &review.text));
            if case == "revoke" {
                b.manage_plugin(Revoke(receiver))?;
                wait(&b, |s| s.approval.is_none());
                assert!(b.approve_action(review).is_err());
                return Ok(());
            }
            b.approve_action(review)?;
            assert!(b.approve_action(repeated).is_err());
            SAMPLE
        }
    };
    super::panel::result(&mut page, &changes, 21, status)?;
    assert_eq!(text(&page, 21).contains(SAMPLE), case == "share");
    assert_eq!(
        count.load(Ordering::Relaxed),
        usize::from(case != "decline")
    );
    assert!(b.review_action(id).is_err());
    Ok(())
}
