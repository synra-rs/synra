//! Fixed Windows keyboard batches for a single locally reviewed window.
use super::foreground::{Window, focused};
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

pub(super) fn bind(text: &str, origin: &mut Option<std::sync::Arc<str>>) -> Option<super::Effect> {
    let keys = chord(text)?;
    let (target, label) = Window::capture()?;
    *origin = Some(label.into());
    Some(super::Effect::Apply(Box::new(move |_| send(target, keys))))
}

fn send(target: Window, (modifier, key): (VK, VK)) -> bool {
    let input = sequence(modifier, key);
    if !HWND::GetForegroundWindow()
        .is_some_and(|h| h.GetWindowThreadProcessId().1 == std::process::id())
        || !idle(key)
        || !target.unchanged()
        || !target.window.SetForegroundWindow()
    {
        return false;
    }
    // Activation may be asynchronous. Never wait for a future focus change
    // or retry a short write. Windows has no HWND-addressed SendInput.
    target.unchanged()
        && focused(&target.window, target.owner.0).as_ref() == Some(&target.focus)
        && idle(key)
        && HWND::GetForegroundWindow().as_ref() == Some(&target.window)
        && matches!(w::SendInput(&input), Ok(4))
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
