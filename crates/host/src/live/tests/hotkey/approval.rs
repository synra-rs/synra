//! Real Wasm and the asynchronous OS adapter path, with an inert output.
use super::*;
use crate::ReviewAction::SimulateKeys;
use parking_lot::Mutex;

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn all_preset_shortcuts_run_once_without_focus_handoff() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    let writes = Arc::new(Mutex::new(Vec::new()));
    let captured = writes.clone();
    b.record_action(
        SimulateKeys,
        Arc::new(move |value| {
            captured.lock().push(value.to_owned());
            true
        }),
    )?;
    let first = start(&a, false)?;
    let second = start(&b, true)?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(first))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    let expected = [
        "Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+Z", "Ctrl+Y", "Ctrl+A", "Ctrl+S", "Ctrl+F", "Meta+E",
    ];
    for i in 0..expected.len() as u32 {
        press(&mut page, 100 + i)?;
        result(&mut page, &changes, 200 + i, "按键已发送")?;
        assert!(b.snapshot().approval.is_none());
    }
    assert_eq!(*writes.lock(), expected);
    b.manage_plugin(Revoke(second))?;
    assert!(b.snapshot().approval.is_none());
    Ok(())
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn refused_native_write_returns_failure_without_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    let writes = Arc::new(Mutex::new(0));
    let captured = writes.clone();
    b.record_action(
        SimulateKeys,
        Arc::new(move |_| {
            *captured.lock() += 1;
            false
        }),
    )?;
    let first = start(&a, false)?;
    start(&b, true)?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(first))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "未发送按键")?;
    assert!(b.snapshot().approval.is_none());
    assert_eq!(*writes.lock(), 1);
    Ok(())
}
