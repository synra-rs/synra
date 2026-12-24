//! Opt-in smoke test for a real foreground editor with a known selection.
use super::*;

#[test]
#[ignore = "select the sample in the foreground app and set SYNRA_FIXTURE_PID"]
fn selected_sample_in_foreground() -> anyhow::Result<()> {
    let pid: u32 = std::env::var("SYNRA_FIXTURE_PID")?.parse()?;
    let target = Window::bind().ok_or_else(|| anyhow::anyhow!("foreground binding"))?;
    anyhow::ensure!(
        target.owner.1 == pid && target.current(),
        "wrong test foreground"
    );
    let before = clipboard_win::raw::seq_num();
    let result = read(target, true, false);
    anyhow::ensure!(
        result.as_deref() == Some("选区测试 Synra 123"),
        "sample did not match"
    );
    assert_eq!(before, clipboard_win::raw::seq_num());
    Ok(())
}

#[test]
#[ignore = "requires scripts/selection-copy.ps1"]
fn copy_only_control_does_not_return_stale_text() -> anyhow::Result<()> {
    let pid: u32 = std::env::var("SYNRA_FIXTURE_PID")?.parse()?;
    let before = clipboard_win::raw::seq_num();
    // The fixture counts actual key events. Only the authorized request
    // should cause a shortcut. Neither request should return clipboard data.
    for granted in [false, true] {
        let (target, label) =
            Window::capture().ok_or_else(|| anyhow::anyhow!("foreground binding"))?;
        anyhow::ensure!(
            target.owner.1 == pid && target.current() && label.starts_with("SynraCopyFixture\n"),
            "wrong copy fixture"
        );
        let result = read(target, true, granted);
        anyhow::ensure!(result.is_none(), "returned text without a new copy");
        assert_eq!(before, clipboard_win::raw::seq_num());
    }
    Ok(())
}
