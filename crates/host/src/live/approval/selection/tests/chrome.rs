//! Interactive Windows smoke test. Only send keys to our disposable browser.

use crate::live::approval::{Effect, foreground::Window, keyboard, selection};
use std::time::{Duration, Instant};
use synra_core::plugin_events::ActionOutcome;
use winsafe::{self as w, co};

const SELECTION: &str = "Synra 网页";
const PASTE: &str = "phone 手机\nline two";
struct Restore(String);
impl Drop for Restore {
    fn drop(&mut self) {
        if let Ok(text) = clipboard_win::get_clipboard_string()
            && (text == SELECTION || text == PASTE)
        {
            let _ = clipboard_win::set_clipboard_string(&self.0);
        }
    }
}

fn fixture(pid: u32, title: &str) -> anyhow::Result<Window> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some((target, label)) = Window::capture()
            && target.owner.1 == pid
            && label.starts_with(title)
            && target.current()
        {
            return Ok(target);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    anyhow::bail!("test page did not reach {title} in foreground")
}

#[test]
#[ignore = "temporarily replaces a plain text clipboard"]
fn paste_checks_the_published_text_before_dispatch() {
    let _restore = Restore(clipboard_win::get_clipboard_string().unwrap());
    let Effect::Paste(write) = keyboard::paste(Box::new(|chord| {
        chord == "Ctrl+V" && clipboard_win::get_clipboard_string().as_deref().ok() == Some(PASTE)
    })) else {
        unreachable!()
    };
    assert_eq!(write(PASTE), ActionOutcome::PasteSent);
}

#[test]
#[ignore = "requires the disposable browser selection fixture in the foreground"]
fn browser_reads_selection_without_clipboard() -> anyhow::Result<()> {
    let pid = std::env::var("SYNRA_FIXTURE_PID")?.parse()?;
    let target = fixture(pid, "SynraSelectionFixture")?;
    let before = clipboard_win::raw::seq_num().unwrap();
    let text = selection::selected(
        &target,
        true,
        false,
        Instant::now() + Duration::from_secs(2),
    );
    anyhow::ensure!(text.as_deref() == Some(SELECTION), "UIA selection mismatch");
    assert_eq!(before, clipboard_win::raw::seq_num().unwrap());
    Ok(())
}

#[test]
#[ignore = "interactive Chrome test, temporarily replaces a plain text clipboard"]
fn chrome_selection_and_paste() -> anyhow::Result<()> {
    let pid: u32 = std::env::var("SYNRA_FIXTURE_PID")?.parse()?;
    let _restore = Restore(clipboard_win::get_clipboard_string().unwrap());
    let target = fixture(pid, "SynraSelectionFixture")?;
    std::thread::sleep(Duration::from_millis(400));
    let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).unwrap();
    let client = uiautomation::UIAutomation::new_direct().unwrap();
    let deadline = || Instant::now() + Duration::from_secs(2);
    let before = clipboard_win::raw::seq_num();
    let text = selection::selected(&target, true, true, deadline());
    anyhow::ensure!(text.as_deref() == Some(SELECTION), "selection probe failed");
    // A direct UIA read does not trigger the fixture's copy event. In that
    // case explicitly advance the disposable page to the paste step.
    let copied = if clipboard_win::raw::seq_num() != before {
        text
    } else {
        selection::focus::fresh_copy(&client, &target, deadline())
    };
    anyhow::ensure!(
        copied.as_deref() == Some(SELECTION),
        "Ctrl+C did not return the fixture selection"
    );
    let field = fixture(pid, "SynraPasteFixture")?;
    assert!(selection::selected(&field, true, true, deadline()).is_none_or(|s| s.is_empty()));
    let Some(Effect::Apply(keys)) = keyboard::bind("Ctrl+V") else {
        anyhow::bail!("bind")
    };
    let Effect::Paste(paste) = keyboard::paste(keys) else {
        anyhow::bail!("paste")
    };
    assert!(field.current());
    assert_eq!(paste(PASTE), ActionOutcome::PasteSent);
    fixture(pid, "SynraPastePassed")?;
    Ok(())
}
