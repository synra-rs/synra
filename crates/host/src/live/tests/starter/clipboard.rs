use super::*;
use parking_lot::Mutex;

const SAMPLE: &str = "接收端人工确认 🙂";

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn confirmed_write() -> Result<()> {
    exercise("written")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn declined_without_opening_text() -> Result<()> {
    exercise("declined")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn failed_native_write() -> Result<()> {
    exercise("clipboardFailed")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn unpair_invalidates_review() -> Result<()> {
    exercise("forget")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn revoke_invalidates_review() -> Result<()> {
    exercise("revoke")
}

#[test]
#[ignore = "requires scripts/starter.ps1 and waits for the 30-second review deadline"]
fn unattended_request_expires_without_a_write() -> Result<()> {
    exercise("expired")
}

fn exercise(case: &'static str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let writes = Arc::new(Mutex::new(Vec::new()));
    let captured = writes.clone();
    b.record_clipboard(Arc::new(move |text| {
        captured.lock().push(text.to_owned());
        case != "clipboardFailed"
    }))?;
    let first = start(&a, true)?;
    let second = start_with(&b, true, true)?;
    discover(&a, &b)?;
    let sent = a.invoke_plugin(
        first.clone(),
        "starter.clipboard-write",
        json!({"target":b.snapshot().local_id, "requestId":case, "text":SAMPLE}),
    )?;
    assert_eq!(sent["status"], "queued");
    let poll = || {
        a.invoke_plugin(
            first.clone(),
            "starter.response-poll",
            json!({"requestId":case}),
        )
    };
    let snapshot = wait(&b, |s| s.clipboard.is_some());
    let prompt = snapshot.clipboard.as_ref().unwrap();
    assert_eq!(prompt.peer, a.snapshot().local_id);
    assert_eq!(prompt.plugin, second);
    assert!(!format!("{snapshot:?}").contains(SAMPLE));
    assert_eq!(poll()?["status"], "pending");
    assert!(writes.lock().is_empty());
    let id = prompt.id;
    if case == "expired" {
        let held = b.review_clipboard(id)?;
        let updates = b.subscribe();
        let expired = block_on(smol::future::race(
            async {
                while let Ok(snapshot) = updates.recv().await {
                    if snapshot.clipboard.is_none() {
                        return true;
                    }
                }
                false
            },
            async {
                smol::Timer::after(Duration::from_secs(34)).await;
                false
            },
        ));
        assert!(expired);
        assert!(b.approve_clipboard(held).is_err());
        assert!(writes.lock().is_empty());
    } else if case == "declined" {
        b.decline_clipboard(id)?;
        assert!(writes.lock().is_empty());
    } else {
        let review = b.review_clipboard(id)?;
        assert_eq!(&*review.text, SAMPLE);
        let duplicate = b.review_clipboard(id)?;
        let mut changed = b.review_clipboard(id)?;
        changed.text = "replacement".into();
        assert!(b.approve_clipboard(changed).is_err());
        assert!(writes.lock().is_empty());
        if matches!(case, "forget" | "revoke") {
            if case == "forget" {
                b.pairing(Forget(prompt.peer))?;
            } else {
                b.manage_plugin(Revoke(second))?;
            }
            wait(&b, |s| s.clipboard.is_none());
            assert!(b.approve_clipboard(review).is_err());
            assert!(writes.lock().is_empty());
            return Ok(());
        }
        assert_eq!(b.approve_clipboard(review).is_ok(), case == "written");
        assert!(b.approve_clipboard(duplicate).is_err());
        assert_eq!(writes.lock().as_slice(), &[SAMPLE]);
    }
    let count = b
        .diagnostics()
        .after(0)
        .iter()
        .filter(|entry| entry.event == Event::ClipboardWritten)
        .count();
    assert_eq!(count, usize::from(case == "written"));
    assert!(b.review_clipboard(id).is_err());
    wait(&b, |s| s.clipboard.is_none());
    let deadline = std::time::Instant::now() + LIMIT;
    loop {
        let result = poll()?;
        if result["status"] != "pending" {
            if case == "written" {
                assert_eq!(result["status"], "ok");
                assert_eq!(result["value"]["status"], "written");
            } else {
                assert_eq!(result["status"], "error");
                assert_eq!(result["code"], case);
            }
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(poll().is_err());
    Ok(())
}
