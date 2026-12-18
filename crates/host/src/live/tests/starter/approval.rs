use super::*;
use parking_lot::Mutex;

const SAMPLE: &str = "接收端人工确认 🙂";

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn confirmed_write() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "written")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn declined_without_opening_text() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "declined")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn failed_native_write() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "clipboardFailed")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn unpair_invalidates_review() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "forget")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn revoke_invalidates_review() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "revoke")
}

#[test]
#[ignore = "requires scripts/starter.ps1 and waits for the 30-second review deadline"]
fn unattended_request_expires_without_a_write() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "expired")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn browser_accepts_canonical_link_once() -> Result<()> {
    exercise(ReviewAction::OpenUrl, "dispatched")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn rejected_browser_handoff_is_not_success() -> Result<()> {
    exercise(ReviewAction::OpenUrl, "openFailed")
}

fn exercise(action: ReviewAction, case: &'static str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let writes = Arc::new(Mutex::new(Vec::new()));
    let captured = writes.clone();
    b.record_action(
        action,
        Arc::new(move |text| {
            captured.lock().push(text.to_owned());
            !matches!(case, "clipboardFailed" | "openFailed")
        }),
    )?;
    let first = start(&a, true)?;
    let second = start_with(&b, true, &[action])?;
    discover(&a, &b)?;
    let (name, mut args, expected) = match action {
        ReviewAction::WriteClipboard => ("starter.clipboard-write", json!({"text":SAMPLE}), SAMPLE),
        ReviewAction::ReadSelection => unreachable!("covered by the selection fixture"),
        ReviewAction::SimulateKeys => unreachable!("covered by Hotkey"),
        ReviewAction::OpenApplication => unreachable!("covered by the application fixture"),
        ReviewAction::OpenUrl => (
            "starter.open-url",
            json!({"url":"https://EXAMPLE.org:443/中文?q=only-for-review"}),
            "https://example.org/%E4%B8%AD%E6%96%87?q=only-for-review",
        ),
    };
    args["target"] = json!(b.snapshot().local_id);
    args["requestId"] = json!(case);
    let sent = a.invoke_plugin(first.clone(), name, args)?;
    assert_eq!(sent["status"], "queued");
    let poll = || {
        a.invoke_plugin(
            first.clone(),
            "starter.response-poll",
            json!({"requestId":case}),
        )
    };
    let snapshot = wait(&b, |s| s.approval.is_some());
    let prompt = snapshot.approval.as_ref().unwrap();
    assert_eq!(prompt.action, action);
    assert!(!format!("{snapshot:?}").contains("only-for-review"));
    assert_eq!(prompt.peer, a.snapshot().local_id);
    assert_eq!(prompt.plugin, second);
    assert!(!format!("{snapshot:?}").contains(SAMPLE));
    assert_eq!(poll()?["status"], "pending");
    assert!(writes.lock().is_empty());
    let id = prompt.id;
    let success = matches!(case, "written" | "dispatched");
    if case == "expired" {
        let held = b.review_action(id)?;
        let updates = b.subscribe();
        let expired = block_on(smol::future::race(
            async {
                while let Ok(snapshot) = updates.recv().await {
                    if snapshot.approval.is_none() {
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
        assert!(b.approve_action(held).is_err());
        assert!(writes.lock().is_empty());
    } else if case == "declined" {
        b.decline_action(id)?;
        assert!(writes.lock().is_empty());
    } else {
        let review = b.review_action(id)?;
        assert_eq!(&*review.text, expected);
        if action == ReviewAction::OpenUrl {
            assert_eq!(review.origin.as_deref(), Some("https://example.org"));
            let mut wrong = b.review_action(id)?;
            wrong.origin = Some("https://other.test".into());
            assert!(b.approve_action(wrong).is_err());
            let mut wrong = b.review_action(id)?;
            wrong.prompt.action = ReviewAction::WriteClipboard;
            assert!(b.approve_action(wrong).is_err());
        }
        let duplicate = b.review_action(id)?;
        let mut changed = b.review_action(id)?;
        changed.text = "replacement".into();
        assert!(b.approve_action(changed).is_err());
        assert!(writes.lock().is_empty());
        if matches!(case, "forget" | "revoke") {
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
        assert_eq!(b.approve_action(review).is_ok(), success);
        assert!(b.approve_action(duplicate).is_err());
        assert_eq!(writes.lock().as_slice(), &[expected]);
    }
    let count = b
        .diagnostics()
        .after(0)
        .iter()
        .filter(|entry| {
            entry.event
                == match action {
                    ReviewAction::WriteClipboard => Event::ClipboardWritten,
                    ReviewAction::OpenUrl => Event::UrlDispatched,
                    ReviewAction::OpenApplication => Event::ApplicationStarted,
                    ReviewAction::SimulateKeys => Event::ShortcutSent,
                    ReviewAction::ReadSelection => Event::SelectionApproved,
                }
        })
        .count();
    assert_eq!(count, usize::from(success));
    assert!(b.review_action(id).is_err());
    wait(&b, |s| s.approval.is_none());
    let deadline = std::time::Instant::now() + LIMIT;
    loop {
        let result = poll()?;
        if result["status"] != "pending" {
            if success {
                assert_eq!(result["status"], "ok");
                assert_eq!(result["value"]["status"], case);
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

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn link_and_text_compete_for_one_prompt_without_replacing_it() -> Result<()> {
    use ReviewAction::*;
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    for action in [WriteClipboard, OpenUrl] {
        b.record_action(action, Arc::new(|_| panic!("not approved")))?;
    }
    let first = start(&a, true)?;
    start_with(&b, true, &[WriteClipboard, OpenUrl])?;
    discover(&a, &b)?;
    let peer = b.snapshot().local_id;
    let sent = a.invoke_plugin(
        first.clone(),
        "starter.open-url",
        json!({"target":peer,"requestId":"link","url":"https://example.org/"}),
    )?;
    assert_eq!(sent["status"], "queued");
    let snapshot = wait(&b, |s| s.approval.is_some());
    let prompt = snapshot.approval.as_ref().unwrap();
    assert_eq!(prompt.action, OpenUrl);
    a.invoke_plugin(
        first.clone(),
        "starter.clipboard-write",
        json!({"target":peer,"requestId":"text","text":SAMPLE}),
    )?;
    let deadline = std::time::Instant::now() + LIMIT;
    loop {
        let result = a.invoke_plugin(
            first.clone(),
            "starter.response-poll",
            json!({"requestId":"text"}),
        )?;
        if result["status"] != "pending" {
            assert_eq!(result["code"], "busy");
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(b.review_action(prompt.id)?.prompt, *prompt);
    b.decline_action(prompt.id)?;
    Ok(())
}
