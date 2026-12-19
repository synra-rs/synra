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

fn sequence(modifier: VK, key: VK) -> [HwKbMouse; 4] {
    let event = |vk, mut flags| {
        if vk == VK::LWIN {
            flags |= KEYEVENTF::EXTENDEDKEY;
        }
        HwKbMouse::Kb(KEYBDINPUT {
            wVk: vk,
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
