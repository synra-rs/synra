//! Fixed shortcuts for the current foreground window. Never activate another window.

use winsafe::{
    self as w, HWND, HwKbMouse, KEYBDINPUT,
    co::{KEYEVENTF, VK},
};

fn chord(text: &str) -> Option<(VK, VK)> {
    let key = match text {
        "Ctrl+C" => VK::CHAR_C,
        "Ctrl+X" => VK::CHAR_X,
        "Ctrl+V" => VK::CHAR_V,
        "Ctrl+Z" => VK::CHAR_Z,
        "Ctrl+Y" => VK::CHAR_Y,
        "Ctrl+A" => VK::CHAR_A,
        "Ctrl+S" => VK::CHAR_S,
        "Ctrl+F" => VK::CHAR_F,
        "Meta+E" => return Some((VK::LWIN, VK::CHAR_E)),
        _ => return None,
    };
    Some((VK::CONTROL, key))
}

fn idle(key: VK) -> bool {
    ![
        VK::CONTROL,
        VK::SHIFT,
        VK::MENU,
        VK::LWIN,
        VK::RWIN,
        VK::LBUTTON,
        VK::RBUTTON,
        VK::MBUTTON,
        VK::XBUTTON1,
        VK::XBUTTON2,
        key,
    ]
    .into_iter()
    .any(w::GetAsyncKeyState)
}

pub(super) fn bind(text: &str) -> Option<super::Effect> {
    let (modifier, key) = chord(text)?;
    let window = HWND::GetForegroundWindow()?;
    let owner = window.GetWindowThreadProcessId();
    // Window titles and process paths are irrelevant for sending shortcuts.
    // A focused child may belong to a different thread in modern applications.
    let focus = w::GetGUIThreadInfo(owner.0).ok()?.hwndFocus;
    Some(super::Effect::Apply(Box::new(move |_| {
        let Ok(current) = w::GetGUIThreadInfo(owner.0) else {
            return false;
        };
        if current.hwndActive != window
            || current.hwndFocus != focus
            || window.GetWindowThreadProcessId() != owner
            || !window.IsWindowEnabled()
            || window.IsIconic()
            || !idle(key)
            || HWND::GetForegroundWindow().as_ref() != Some(&window)
        {
            return false;
        }
        matches!(w::SendInput(&sequence(modifier, key)), Ok(4))
    })))
}

pub(super) fn copy(target: &super::foreground::Window) -> bool {
    if !target.current() || !idle(VK::CHAR_C) {
        return false;
    }
    matches!(w::SendInput(&sequence(VK::CONTROL, VK::CHAR_C)), Ok(4))
}

/// Closing the writer can advance the sequence when Windows synthesizes
/// formats. Reopen and compare the bounded text before sending any keys.
pub(super) fn paste(send: Box<dyn FnOnce(&str) -> bool + Send>) -> super::Effect {
    use clipboard_win::{Clipboard, formats, raw};
    use synra_core::plugin_events::ActionOutcome;
    super::Effect::Paste(Box::new(move |text| {
        if clipboard_win::set_clipboard_string(text).is_err() {
            return ActionOutcome::Failed;
        }
        let sequence = {
            let Ok(_lock) = Clipboard::new_attempts(10) else {
                return ActionOutcome::ClipboardOnly;
            };
            if raw::size(formats::CF_UNICODETEXT).is_none_or(|n| n.get() > 4096)
                || clipboard_win::get::<String, _>(formats::Unicode)
                    .ok()
                    .as_deref()
                    != Some(text)
            {
                return ActionOutcome::ClipboardOnly;
            }
            raw::seq_num()
        };
        if sequence.is_some() && sequence == raw::seq_num() && send("Ctrl+V") {
            ActionOutcome::PasteSent
        } else {
            ActionOutcome::ClipboardOnly
        }
    }))
}

fn sequence(modifier: VK, key: VK) -> [HwKbMouse; 4] {
    let event = |vk: VK, mut flags| {
        if vk == VK::LWIN {
            flags |= KEYEVENTF::EXTENDEDKEY;
        }
        HwKbMouse::Kb(KEYBDINPUT {
            wVk: vk,
            wScan: w::MapVirtualKey(u32::from(vk.raw()), w::co::MAPVK::VK_TO_VSC) as u16,
            dwFlags: flags,
            ..Default::default()
        })
    };
    [
        event(modifier, KEYEVENTF::NoValue),
        event(key, KEYEVENTF::NoValue),
        event(key, KEYEVENTF::KEYUP),
        event(modifier, KEYEVENTF::KEYUP),
    ]
}

#[test]
fn fixed_batches_release_each_key_in_reverse_order() {
    for name in [
        "Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+Z", "Ctrl+Y", "Ctrl+A", "Ctrl+S", "Ctrl+F", "Meta+E",
    ] {
        let (modifier, key) = chord(name).unwrap();
        let batch = sequence(modifier, key);
        for (i, expected) in [modifier, key, key, modifier].into_iter().enumerate() {
            let HwKbMouse::Kb(event) = batch[i] else {
                unreachable!()
            };
            assert_eq!(event.wVk, expected);
            assert_eq!(
                event.dwFlags & KEYEVENTF::KEYUP,
                if i < 2 {
                    KEYEVENTF::NoValue
                } else {
                    KEYEVENTF::KEYUP
                }
            );
            assert_eq!(
                event.dwFlags & KEYEVENTF::EXTENDEDKEY != KEYEVENTF::NoValue,
                expected == VK::LWIN
            );
        }
    }
    assert!(chord("Meta+R").is_none());
}
