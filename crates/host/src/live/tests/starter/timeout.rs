//! Both an admission failure and a refused delivery leave the business result unknown.
use super::*;
use std::time::Instant;
use synra_protocol::ErrorCode;

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn no_peer_plugin_times_out_once_without_replaying_the_action() -> Result<()> {
    missing_reply(false)
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn admitted_messages_without_a_subscription_do_not_trigger_retries() -> Result<()> {
    missing_reply(true)
}

fn missing_reply(installed: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (sender, peer) = hosts(&dir)?;
    let key = start(&sender, true)?;
    if installed {
        start(&peer, false)?;
    }
    discover(&sender, &peer)?;
    let mut page = block_on(sender.open_plugin_page(key.clone()))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    let target = peer.snapshot().local_id;
    let args = json!({"target":target,"requestId":"background"});
    let queue = sender.invoke_plugin(key.clone(), "starter.inspect", args)?;
    assert_eq!(queue["status"], "queued");
    let poll = || {
        sender.invoke_plugin(
            key.clone(),
            "starter.response-poll",
            json!({"requestId":"background"}),
        )
    };
    assert_eq!(poll()?["status"], "pending");

    let start = Instant::now();
    press(&mut page, 30)?;
    assert!(text(&page, 21).contains("等待对端回执"));
    let expired = block_on(smol::future::race(
        async {
            while changes.changed().await {
                let update = page.refresh()?.await;
                page.apply(update)?;
                if text(&page, 21).contains("未收到执行结果") {
                    return Ok::<_, anyhow::Error>(true);
                }
            }
            Ok(false)
        },
        async {
            smol::Timer::after(Duration::from_secs(9)).await;
            Ok(false)
        },
    ))?;
    assert!(expired);
    assert!(start.elapsed() >= Duration::from_millis(4999));
    assert!(page.session().unwrap().activation(22).is_none());
    assert!(page.session().unwrap().activation(30).is_some());
    assert_eq!(
        poll()?,
        json!({"requestId":"background","status":"error","code":"timeout"})
    );
    assert!(poll().is_err());
    let update = block_on(page.refresh()?);
    page.apply(update)?;
    assert!(text(&page, 21).contains("未收到执行结果"));
    let (sent, _) = sender.plugin_events()?;
    let received = peer.plugin_events()?.1;
    assert_eq!(
        sent.admitted + sent.failed,
        2,
        "one action and one page send"
    );
    assert_eq!(received.delivered, 0);
    if installed {
        assert_eq!(sent.admitted, 2, "{sent:?}");
        assert_eq!(received.refused, 2);
        for send in &sent.recent {
            assert!(
                received
                    .recent
                    .iter()
                    .any(|item| item.request_id == send.request
                        && item.error == Some(ErrorCode::CapabilityDenied))
            );
        }
    } else {
        assert_eq!(sent.failed, 2);
        assert_eq!(received.refused, 0);
        assert!(
            sent.recent
                .iter()
                .all(|item| item.admission == Err(ErrorCode::Unsupported))
        );
    }
    println!("OK: Starter timed out both requests with exactly two sends");
    Ok(())
}
