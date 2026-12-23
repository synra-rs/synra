//! Web content often has no HWND. Follow only the focused UIA branch, never
//! enumerate tabs or fall back to the document's complete text.
use super::{Instant, UIAutomation, Window, selected_range};
use crate::live::approval::fresh;
use clipboard_win::{formats, raw};
use uiautomation::{UIElement, types::ControlType};

pub(super) fn supported(target: &Window) -> bool {
    web_content(&target.executable, || {
        target.window.GetClassName().as_deref() == Ok("Chrome_WidgetWin_1")
    })
}

fn web_content(executable: &str, chromium_window: impl FnOnce() -> bool) -> bool {
    match executable {
        "chrome.exe" | "msedge.exe" | "brave.exe" | "vivaldi.exe" | "opera.exe" | "firefox.exe" => {
            true
        }
        // The packaged Codex app runs ChatGPT.exe. Its renderer has a virtual
        // UIA focus, not a native Edit HWND. Exclude console and helper windows.
        "chatgpt.exe" | "codex.exe" => chromium_window(),
        _ => false,
    }
}

pub(super) fn selected(
    client: &UIAutomation,
    target: &Window,
    copy: bool,
    deadline: Instant,
) -> Option<String> {
    let focus = client.get_focused_element().ok()?;
    if !safe_focus(&focus, target.owner.1) {
        return None;
    }
    let same = || {
        let Some(current) = client.get_focused_element().ok() else {
            return false;
        };
        safe_focus(&current, target.owner.1)
            && client.compare_elements(&focus, &current).unwrap_or(false)
            && target.current()
    };
    if let Some(text) = focused_range(client, &focus, deadline).filter(|s| !s.is_empty()) {
        return same().then_some(text);
    }
    if !copy || !same() || Instant::now() >= deadline {
        return None;
    }
    let text = fresh_copy(client, target, deadline)?;
    same().then_some(text)
}

fn safe_focus(element: &UIElement, pid: u32) -> bool {
    element.get_process_id().ok() == Some(pid)
        && element.is_password().ok() == Some(false)
        && element.is_enabled().ok() == Some(true)
        && element.is_offscreen().ok() == Some(false)
}

fn focused_range(client: &UIAutomation, focus: &UIElement, deadline: Instant) -> Option<String> {
    let walker = client.get_raw_view_walker().ok()?;
    let mut node = focus.clone();
    for _ in 0..12 {
        if Instant::now() >= deadline || node.is_password().ok()? {
            return None;
        }
        match node.get_control_type().ok()? {
            ControlType::Edit | ControlType::Document => return selected_range(&node),
            ControlType::Window => return None,
            _ => node = walker.get_parent(&node).ok()?,
        }
    }
    None
}

pub(super) fn fresh_copy(
    client: &UIAutomation,
    target: &Window,
    deadline: Instant,
) -> Option<String> {
    fresh::read(client, target, deadline, || {
        if raw::size(formats::CF_UNICODETEXT)?.get() > 4096 {
            return None;
        }
        clipboard_win::get(formats::Unicode).ok()
    })
}

#[test]
fn codex_uses_the_guarded_web_selection_path_only_for_chromium_windows() {
    for name in ["chatgpt.exe", "codex.exe"] {
        assert!(web_content(name, || true));
        assert!(!web_content(name, || false));
    }
    assert!(!web_content("other.exe", || true));
    assert!(!web_content("explorer.exe", || false));
    assert!(web_content("firefox.exe", || false));
}
