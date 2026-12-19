use super::*;
use parking_lot::Mutex;

const SAMPLE: &str = "无需弹窗 🙂";

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn granted_write_without_review() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "written")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn failed_native_write() -> Result<()> {
    exercise(ReviewAction::WriteClipboard, "clipboardFailed")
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
    start_with(&b, true, &[action])?;
    discover(&a, &b)?;
    let (name, mut args, expected) = match action {
        ReviewAction::WriteClipboard => ("starter.clipboard-write", json!({"text":SAMPLE}), SAMPLE),
        ReviewAction::SendSelection | ReviewAction::ReadSelection => {
            unreachable!("covered by the selection fixture")
        }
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
    let success = matches!(case, "written" | "dispatched");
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
    let snapshot = b.snapshot();
    assert!(snapshot.approval.is_none());
    assert!(!format!("{snapshot:?}").contains("only-for-review"));
    assert!(!format!("{snapshot:?}").contains(SAMPLE));
    assert_eq!(writes.lock().as_slice(), &[expected]);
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
                    ReviewAction::SendSelection => unreachable!("uses the outbox"),
                }
        })
        .count();
    assert_eq!(count, usize::from(success));
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn blocked_or_revoked_peer_cannot_use_the_granted_action() -> Result<()> {
    for revoke in [false, true] {
        let dir = tempfile::tempdir()?;
        let (a, b) = hosts(&dir)?;
        let writes = Arc::new(Mutex::new(0));
        let count = writes.clone();
        b.record_action(
            ReviewAction::WriteClipboard,
            Arc::new(move |_| {
                *count.lock() += 1;
                true
            }),
        )?;
        let first = start(&a, true)?;
        let second = start_with(&b, true, &[ReviewAction::WriteClipboard])?;
        discover(&a, &b)?;
        if revoke {
            b.manage_plugin(Revoke(second))?;
        } else {
            b.forget_test_peer(a.snapshot().local_id)?;
        }
        let sent = a.invoke_plugin(
            first,
            "starter.clipboard-write",
            json!({"target":b.snapshot().local_id,"requestId":"denied","text":SAMPLE}),
        )?;
        if sent["status"] == "queued" {
            let end = std::time::Instant::now() + LIMIT;
            while a.plugin_events()?.0.recent.is_empty() {
                assert!(std::time::Instant::now() < end);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(b.snapshot().approval.is_none());
        assert_eq!(*writes.lock(), 0);
    }
    Ok(())
}
