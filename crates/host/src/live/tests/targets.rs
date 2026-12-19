//! B05. The same controller runs both real plugins. All input is recorded
//! in isolated hosts, including a delayed result after the user switches.
use super::{
    panel::{press, result, text},
    *,
};
use crate::{PluginPage, PointerPhase, ReviewAction, view::Component};
use smol::block_on;
use std::time::Instant;

fn button(page: &PluginPage, name: &str) -> (u32, String) {
    let tree = page.session().unwrap().view().unwrap();
    (10..=15)
        .find_map(|id| match tree.component(id) {
            Some(Component::Button { label, .. }) if label.contains(name) => {
                Some((id, label.to_string()))
            }
            _ => None,
        })
        .expect("paired computer is visible")
}

#[test]
#[ignore = "requires SYNRA_TOUCHPAD_PACKAGE and SYNRA_HOTKEY_PACKAGE"]
fn switching_targets_isolates_late_replies_and_remembered_devices() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (controller, first) = hosts(&dir)?;
    let pad_key = touchpad::remember_target(&controller, &first)?;
    let second = Host::start(profile(&dir, "Office"))?;
    discover(&controller, &second)?;
    let (_, ask) = prompt(&controller, &second)?;
    second.pairing(Accept(ask))?;
    wait(&controller, paired(second.snapshot().local_id));
    wait(&second, paired(controller.snapshot().local_id));

    let (resume, paused) = std::sync::mpsc::channel();
    let paused = parking_lot::Mutex::new(paused);
    second.record_action(
        ReviewAction::SimulateKeys,
        Arc::new(move |_| paused.lock().recv_timeout(LIMIT).is_ok()),
    )?;
    let key = hotkey::start(&controller, false)?;
    hotkey::start(&second, true)?;
    discover(&controller, &first)?;
    discover(&controller, &second)?;
    let open = |key| block_on(controller.open_plugin_page(key));
    let mut board = open(key.clone())?;
    let changes = board.take_changes().unwrap();
    let office = button(&board, "Office").0;
    press(&mut board, office)?;
    press(&mut board, 100)?;
    result(&mut board, &changes, 200, "正在发送按键")?;
    assert!(second.snapshot().approval.is_none());
    press(&mut board, 18)?;
    let receiver = button(&board, "receiver").0;
    press(&mut board, receiver)?;
    assert!(text(&board, 4).contains("receiver"));
    assert!(text(&board, 200).is_empty());

    // Wait for the specific response to reach the controller before checking
    // its view, so a slow network cannot produce a false pass.
    let sent = second.plugin_events()?.0.admitted;
    resume.send(())?;
    let deadline = Instant::now() + LIMIT;
    loop {
        let outgoing = second.plugin_events()?.0;
        if outgoing.admitted > sent
            && let Some(reply) = outgoing.recent.back()
            && controller
                .plugin_events()?
                .1
                .recent
                .iter()
                .any(|r| r.request_id == reply.request)
        {
            break;
        }
        assert!(Instant::now() < deadline, "missing late reply");
        std::thread::sleep(Duration::from_millis(10));
    }
    let fresh = block_on(board.refresh()?);
    board.apply(fresh)?;
    assert!(text(&board, 4).contains("receiver"));
    assert!(text(&board, 200).is_empty());
    drop(board);

    let board = open(key)?;
    assert!(board.session().unwrap().activation(100).is_none());
    assert!(text(&board, 200).is_empty());
    let pad = open(pad_key)?;
    assert!(button(&pad, "receiver").1.contains("上次使用"));
    assert!(!button(&pad, "Office").1.contains("上次使用"));
    assert!(pad.session().unwrap().activation(21).is_none());
    assert!(pad.gesture_offer(4).is_err());
    assert!(
        first
            .snapshot()
            .pointer
            .as_ref()
            .is_none_or(|p| p.phase == PointerPhase::Ended)
    );
    assert!(second.snapshot().pointer.is_none());
    Ok(())
}
