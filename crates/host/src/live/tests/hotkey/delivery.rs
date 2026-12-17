//! Control response order at the network boundary. Replays still pass Core's
//! send policy and use a fresh authenticated envelope on the real connection.
use super::*;

fn capture(host: &Host, duplicate: bool) -> Arc<State> {
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let sim = state.simulation.as_ref().unwrap();
    sim.messages.lock().replace(vec![]);
    sim.duplicate_next.store(duplicate, Ordering::Release);
    state
}

fn eventually(mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < LIMIT, "no matching delivery");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn release(state: &State, index: usize) -> String {
    let sent = &state.simulation.as_ref().unwrap().messages;
    eventually(|| sent.lock().as_ref().unwrap().len() > index);
    let (event, body) = sent.lock().as_mut().unwrap()[index].take().unwrap();
    assert!(state.outgoing.try_send(event).is_ok());
    body
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn reordered_replies_and_duplicate_requests_keep_business_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    b.record_simulated_keys()?;
    let first = start(&a, false)?;
    start(&b, true)?;
    discover(&a, &b)?;
    let sender = capture(&a, true);
    let peer = capture(&b, false);
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 100)?;
    release(&sender, 0);
    eventually(|| b.simulated_keys().unwrap().len() == 1);
    press(&mut page, 102)?;
    release(&sender, 2);
    release(&peer, 1);
    result(&mut page, &changes, 202, "粘贴 · 已执行")?;
    assert!(text(&page, 200).contains("等待"));
    let copy = release(&peer, 0);
    result(&mut page, &changes, 200, "复制 · 已执行")?;

    release(&sender, 1);
    assert_eq!(release(&peer, 2), copy);
    assert_eq!(b.simulated_keys()?.len(), 2);
    Ok(())
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn independent_timeouts_do_not_retry_and_closed_pages_reject_old_results() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    b.record_simulated_keys()?;
    let first = start(&a, false)?;
    start(&b, true)?;
    discover(&a, &b)?;
    let sender = capture(&a, false);
    let peer = capture(&b, false);
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    let start = Instant::now();
    press(&mut page, 100)?;
    // Delay transport so the reply is fresh even after the page deadline.
    std::thread::sleep(Duration::from_millis(450));
    press(&mut page, 102)?;
    std::thread::sleep(Duration::from_millis(1400));
    release(&sender, 0);
    eventually(|| b.simulated_keys().unwrap().len() == 1);
    release(&sender, 1);
    result(&mut page, &changes, 200, "未收到执行结果")?;
    assert!(start.elapsed() >= Duration::from_millis(4999));
    assert!(text(&page, 202).contains("等待"));
    result(&mut page, &changes, 202, "未收到执行结果")?;
    assert_eq!(
        sender
            .simulation
            .as_ref()
            .unwrap()
            .messages
            .lock()
            .as_ref()
            .unwrap()
            .len(),
        2
    );
    press(&mut page, 100)?;
    release(&sender, 2);
    eventually(|| b.simulated_keys().unwrap().len() == 3);
    drop(page);
    assert!(!block_on(changes.changed()));
    let mut page = block_on(a.open_plugin_page(first))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 100)?;
    release(&sender, 3);
    let rejected = a.plugin_events()?.1.refused;
    release(&peer, 0);
    release(&peer, 2);
    eventually(|| a.plugin_events().unwrap().1.refused >= rejected + 2);
    let fresh = block_on(page.refresh()?);
    page.apply(fresh)?;
    assert!(text(&page, 200).contains("等待"));
    release(&peer, 3);
    result(&mut page, &changes, 200, "已执行")?;
    assert_eq!(b.simulated_keys()?.len(), 4);
    Ok(())
}
